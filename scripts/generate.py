"""Generate src/api from the HTTP contract, the isles repository's api/openapi.json.

    python scripts/generate.py [--check] [--spec ../isles/api/openapi.json]

`generate(spec)` returns the text of each file by name: one module for each resource, and `mod.rs`.
"""

import argparse
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
KEYWORDS = {"as", "enum", "fn", "for", "in", "match", "mod", "move", "ref", "type", "use", "where"}
HEADER = "// Generated from the HTTP contract by scripts/generate.py. Do not edit."
# What each module is for, and the contract's tags in it. A type goes in the first module that uses it.
MODULES = {
    "agents": ("Coding agents", ["agents"]),
    "billing": ("Billing", ["billing"]),
    "connections": ("Connections and the ways to make them", ["connection-presets", "connections", "github", "sign-ins"]),
    "environments": ("Environments and their variables", ["environments"]),
    "keys": ("API keys, SSH keys and the key in use", ["keys", "ssh-keys", "whoami"]),
    "logins": ("Device logins", ["cli-logins"]),
    "snapshots": ("Snapshots", ["snapshots"]),
    "sandboxes": ("Sandboxes", ["sandboxes"]),
    "usage": ("Usage and metrics", ["metrics", "usage"]),
}
INTEGERS = {"int32": "i32", "int64": "i64", "uint": "u64", "uint16": "u16", "uint32": "u32", "uint64": "u64"}

# Leaving one of these out of a request keeps the current value, and null clears it.
CLEARABLE = {
    ("AgentSetup", "connection"),
    ("AgentSetup", "model"),
    ("BillingUpdate", "auto_top_up"),
    ("BillingUpdate", "spend_cap_micros"),
    ("Update", "spend_cap_micros"),
}
# Kept out of Debug output.
SECRET = {
    ("ConnectionUpdate", "secret"),
    ("FinishSignIn", "token"),
    ("IssuedKey", "key"),
    ("LoginChallenge", "device_code"),
    ("LoginPoll", "device_code"),
    ("LoginSession", "key"),
    ("NamedInput", "value"),
    ("NewConnection", "secret"),
    ("Node", "token"),
    ("Sandbox", "url_token"),
    ("ValueInput", "value"),
}


def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def pascal(name):
    return "".join(part[:1].upper() + part[1:] for part in re.split(r"[_-]", name))


def field_name(name):
    return f"r#{name}" if name in KEYWORDS else name


def reference(shape):
    return shape["$ref"].split("/")[-1]


def rust_type(shape):
    """The type of a value, and whether it can be null."""
    if shape is True:
        return "serde_json::Value", False
    if "$ref" in shape:
        return reference(shape), False
    if "anyOf" in shape:
        options = [option for option in shape["anyOf"] if option.get("type") != "null"]
        if len(options) != 1 or len(options) == len(shape["anyOf"]):
            raise ValueError(f"unsupported anyOf {shape}")
        return rust_type(options[0])[0], True
    kind = shape["type"]
    if isinstance(kind, list):
        (only,) = [entry for entry in kind if entry != "null"]
        return rust_type({**shape, "type": only})[0], True
    if kind == "array":
        return f"Vec<{optional(*rust_type(shape['items']))}>", False
    if kind == "object":
        if isinstance(shape.get("additionalProperties"), dict):
            return f"BTreeMap<String, {optional(*rust_type(shape['additionalProperties']))}>", False
        raise ValueError(f"unsupported inline object {shape}")
    if kind == "integer":
        if "format" not in shape and shape.get("maximum") == 65535:
            return "u16", False
        return INTEGERS[shape["format"]], False
    return {"string": "String", "boolean": "bool", "number": "f64"}[kind], False


def optional(kind, nullable):
    return f"Option<{kind}>" if nullable else kind


def references(shape):
    if isinstance(shape, dict):
        if "$ref" in shape:
            yield reference(shape)
        for value in shape.values():
            yield from references(value)
    elif isinstance(shape, list):
        for value in shape:
            yield from references(value)


def reachable(schemas, roots):
    seen, queue = set(), list(roots)
    while queue:
        name = queue.pop()
        if name not in seen:
            seen.add(name)
            queue.extend(references(schemas[name]))
    return seen


def has_default(schemas, name):
    """True if every required field of a request has a neutral default. An enum has none."""
    shape = schemas[name]
    if "enum" in shape or "oneOf" in shape or "anyOf" in shape:
        return False
    required = (shape["properties"][field] for field in shape.get("required", []))
    return all("$ref" not in field or has_default(schemas, reference(field)) for field in required)


def enumeration(name, values):
    lines = [
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]",
        "#[non_exhaustive]",
        f"pub enum {name} {{",
    ]
    for value in values:
        lines += [f'#[serde(rename = "{value}")]', f"{pascal(value)},"]
    return lines + ["/// A value this version of the SDK does not know.", "#[serde(other)]", "Unknown,", "}", ""]


def tagged(name, options):
    (tag,) = {key for option in options for key, field in option["properties"].items() if "const" in field}
    lines = [
        "#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]",
        f'#[serde(tag = "{tag}")]',
        "#[non_exhaustive]",
        f"pub enum {name} {{",
    ]
    for option in options:
        value = option["properties"][tag]["const"]
        lines.append(f'#[serde(rename = "{value}")]')
        fields = [(key, field) for key, field in option["properties"].items() if key != tag]
        if not fields:
            lines.append(f"{pascal(value)},")
            continue
        lines.append(f"{pascal(value)} {{")
        for key, field in fields:
            if "default" in field:
                lines.append("#[serde(default)]")
            lines.append(f"{field_name(key)}: {optional(*rust_type(field))},")
        lines.append("},")
    return lines + ["/// A value this version of the SDK does not know.", "#[serde(other)]", "Unknown,", "}", ""]


def structure(schemas, name, shape, sent, received):
    secret = [key for key in shape["properties"] if (name, key) in SECRET]
    derives = ["Clone", "PartialEq"]
    if not secret:
        derives.insert(0, "Debug")
    if sent and has_default(schemas, name):
        derives.append("Default")
    derives.append("Serialize")
    if received:
        derives.append("Deserialize")
    lines = [f"#[derive({', '.join(derives)})]"]
    if not sent:
        lines.append("#[non_exhaustive]")
    lines.append(f"pub struct {name} {{")
    for key, field in shape["properties"].items():
        kind, nullable = rust_type(field)
        absent = key not in shape.get("required", [])
        if (name, key) in CLEARABLE:
            lines.append("/// `None` keeps the current value, and `Some(None)` clears it.")
            kind = f"Option<{kind}>"
        if absent:
            lines.append('#[serde(skip_serializing_if = "Option::is_none")]')
        lines.append(f"pub {field_name(key)}: {optional(kind, nullable or absent)},")
    lines += ["}", ""]
    if secret:
        lines += [
            f"impl fmt::Debug for {name} {{",
            "fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {",
            f'f.debug_struct("{name}")',
        ]
        for key in shape["properties"]:
            value = '&"[hidden]"' if key in secret else f"&self.{field_name(key)}"
            lines.append(f'.field("{key}", {value})')
        lines += [".finish()", "}", "}", ""]
    return lines


def query_name(operation):
    return pascal(operation) + "Query"


def query_structure(name, params):
    lines = [
        f"/// Query parameters of [`Control::{name}`].",
        "#[derive(Debug, Clone, PartialEq, Default, Serialize)]",
        f"pub struct {query_name(name)} {{",
    ]
    for param in params:
        kind, _ = rust_type(param["schema"])
        if not param["required"]:
            lines.append('#[serde(skip_serializing_if = "Option::is_none")]')
        lines.append(f"pub {field_name(param['name'])}: {optional(kind, not param['required'])},")
    return lines + ["}", ""]


def response(entry):
    status = next(key for key in entry["responses"] if key != "default")
    shape = entry["responses"][status].get("content", {}).get("application/json", {}).get("schema")
    name = reference(shape) if shape else "Empty"
    return "()" if name == "Empty" else name


def method(path, verb, entry):
    name = snake(entry["operationId"])
    params = entry.get("parameters", [])
    args = ["&self"]
    for param in (param for param in params if param["in"] == "path"):
        kind, _ = rust_type(param["schema"])
        args.append(f"{param['name']}: {'&str' if kind == 'String' else kind}")
    query = [param for param in params if param["in"] == "query"]
    if query:
        args.append(f"query: &{query_name(name)}")
    body = entry.get("requestBody")
    if body:
        args.append(f"body: &{reference(body['content']['application/json']['schema'])}")
    segments = re.sub(r"{\w+}", "{}", path)
    values = "".join(f", part({value})?" for value in re.findall(r"{(\w+)}", path))
    output = response(entry)
    lines = [f"/// {entry['summary']}."]
    if "description" in entry:
        lines += ["///", *(f"/// {line}".rstrip() for line in entry["description"].splitlines())]
    if "x-permission" in entry:
        lines += ["///", f"/// Needs the `{entry['x-permission']}` permission."]
    target = f'&format!("{segments}"{values})' if values else f'"{path}"'
    call = "self.0.send_empty" if output == "()" else "self.0.send"
    lines += [
        f"pub async fn {name}({', '.join(args)}) -> Result<{output}> {{",
        f"{call}(Method::{verb}, {target}, {'Some(query)' if query else 'NONE'}, {'Some(body)' if body else 'NONE'})",
        ".await",
        "}",
        "",
    ]
    return lines


def declaration(schemas, name, sent, received):
    shape = schemas[name]
    if "enum" in shape:
        return enumeration(name, shape["enum"])
    if "oneOf" in shape:
        return tagged(name, shape["oneOf"])
    if "anyOf" in shape:
        return [
            "#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]",
            "#[serde(untagged)]",
            f"pub enum {name} {{",
            *(f"{reference(option)}(Box<{reference(option)}>)," for option in shape["anyOf"]),
            "}",
            "",
        ]
    return structure(schemas, name, shape, name in sent, name in received)


def imports(body, module, homes):
    """The `use` lines for the names in a module's code."""
    words = set(re.findall(r"\w+", re.sub(r"///.*", "", body)))

    def used(path, *names):
        names = [name for name in names if name in words]
        return [f"use {path}::{{{', '.join(names)}}};"] if names else []

    lines = [*used("std::collections", "BTreeMap"), *used("std", "fmt"), ""]
    lines += [*used("reqwest", "Method"), *used("serde", "Deserialize", "Serialize"), "", "use super::Control;"]
    for other in MODULES:
        if other != module:
            lines += used(f"super::{other}", *(name for name, home in homes.items() if home == other))
    return [*lines, "use crate::error::Result;", *used("crate::transport", "NONE", "part")]


def generate(spec):
    schemas = spec["components"]["schemas"]
    tagged_modules = {tag: module for module, (_, tags) in MODULES.items() for tag in tags}
    entries = {module: [] for module in MODULES}
    for path, methods in spec["paths"].items():
        for verb, entry in methods.items():
            (tag,) = entry["tags"]
            if tag not in tagged_modules:
                raise ValueError(f"add the tag {tag} to a module in MODULES")
            entries[tagged_modules[tag]].append((path, verb.upper(), entry))

    homes, sent, received = {}, set(), set()
    for module, operations in entries.items():
        for _, _, entry in operations:
            requests = reachable(schemas, references(entry.get("requestBody", {})))
            responses = reachable(schemas, references(entry["responses"]))
            sent |= requests
            received |= responses
            for name in requests | responses:
                homes.setdefault(name, module)
    # The transport reads errors, and an empty object carries nothing.
    for name in ("Empty", "Failure", "Problem"):
        homes.pop(name, None)

    files = {}
    for module, (title, _) in MODULES.items():
        lines = ["impl Control {"]
        for operation in entries[module]:
            lines += method(*operation)
        lines += ["}", ""]
        for _, _, entry in entries[module]:
            params = [param for param in entry.get("parameters", []) if param["in"] == "query"]
            if params:
                lines += query_structure(snake(entry["operationId"]), params)
        for name in schemas:
            if homes.get(name) == module:
                lines += declaration(schemas, name, sent, received)
        body = "\n".join(lines)
        head = [HEADER, "", f"//! {title}.", "", *imports(body, module, homes), "", ""]
        files[f"{module}.rs"] = "\n".join(head) + body
    lines = [
        HEADER,
        "",
        "//! The HTTP API: one method on [`Control`] for each operation, and its wire types.",
        "",
        *(f"mod {module};" for module in MODULES),
        "",
        *(f"pub use {module}::*;" for module in MODULES),
        "",
        "use crate::transport::Transport;",
        "",
        "/// The HTTP operations, from [`Isles::api`](crate::Isles::api).",
        "#[derive(Debug, Clone)]",
        "pub struct Control(pub(crate) Transport);",
        "",
    ]
    files["mod.rs"] = "\n".join(lines)
    return {name: formatted(source) for name, source in files.items()}


def formatted(source):
    command = ["rustfmt", "--edition", "2024", "--config-path", str(ROOT / "rustfmt.toml")]
    return subprocess.run(command, input=source, stdout=subprocess.PIPE, check=True, encoding="utf8").stdout


def main():
    parser = argparse.ArgumentParser(description="Generate src/api from the HTTP contract")
    parser.add_argument("--check", action="store_true", help="fail if src/api is out of date")
    parser.add_argument("--spec", type=Path, default=ROOT.parent / "isles/api/openapi.json")
    args = parser.parse_args()
    target = ROOT / "src/api"
    files = generate(json.loads(args.spec.read_text(encoding="utf8")))
    current = {path.name: path.read_text(encoding="utf8") for path in target.glob("*.rs")}
    if args.check:
        stale = sorted(name for name in files.keys() | current.keys() if files.get(name) != current.get(name))
        if stale:
            raise SystemExit(f"src/api is out of date ({', '.join(stale)}): run scripts/generate.py")
        return
    target.mkdir(exist_ok=True)
    for name, source in files.items():
        (target / name).write_text(source, encoding="utf8", newline="\n")
    for name in current.keys() - files.keys():
        if current[name].startswith(HEADER):
            (target / name).unlink()


if __name__ == "__main__":
    main()
