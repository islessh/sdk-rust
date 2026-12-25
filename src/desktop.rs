use std::fmt;
use std::sync::Arc;

use reqwest::Method;
use serde::Serialize;
use serde_json::json;

use crate::error::{Error, Result};
use crate::sandbox::Inner;

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    #[default]
    Left,
    Middle,
    Right,
}

/// One desktop action. Positions are in pixels from the top left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum DesktopAction {
    Move {
        x: i32,
        y: i32,
    },
    Click {
        x: i32,
        y: i32,
        button: Button,
        count: u32,
    },
    Down {
        button: Button,
    },
    Up {
        button: Button,
    },
    /// Scroll by wheel notches. Down and right are positive.
    Scroll {
        dx: i32,
        dy: i32,
    },
    /// Type text, whatever the keyboard layout.
    Text {
        text: String,
    },
    /// Press a key or a combination, such as `enter` or `ctrl+shift+t`.
    Key {
        key: String,
    },
    /// Put text on the clipboard, for the next paste.
    Clipboard {
        text: String,
    },
}

/// A sandbox's desktop. It starts on first use or when a program opens a window.
#[derive(Clone)]
pub struct Desktop(pub(crate) Arc<Inner>);

impl Desktop {
    /// The screen as a PNG.
    pub async fn screenshot(&self) -> Result<Vec<u8>> {
        self.0.node_bytes("/v1/desktop/screenshot").await
    }

    /// Perform actions in order. Returns once the display has processed them all.
    pub async fn input(&self, actions: &[DesktopAction]) -> Result<()> {
        let body = json!({ "actions": actions }).to_string();
        let body = Some(("application/json", body.into()));
        let done = self.0.node(Method::POST, "/v1/desktop/input", body).await;
        done.map(drop)
    }

    /// Click the left button. [`input`](Desktop::input) can click others, or more than once.
    pub async fn click(&self, x: i32, y: i32) -> Result<()> {
        let click = DesktopAction::Click {
            x,
            y,
            button: Button::Left,
            count: 1,
        };
        self.input(&[click]).await
    }

    pub async fn move_to(&self, x: i32, y: i32) -> Result<()> {
        self.input(&[DesktopAction::Move { x, y }]).await
    }

    /// Press a button at one position and release it at another.
    pub async fn drag(&self, from: (i32, i32), to: (i32, i32), button: Button) -> Result<()> {
        self.input(&[
            DesktopAction::Move { x: from.0, y: from.1 },
            DesktopAction::Down { button },
            DesktopAction::Move { x: to.0, y: to.1 },
            DesktopAction::Up { button },
        ])
        .await
    }

    /// Type text, whatever the keyboard layout.
    pub async fn type_text(&self, text: impl Into<String>) -> Result<()> {
        self.input(&[DesktopAction::Text { text: text.into() }]).await
    }

    /// Press a key or a combination, such as `enter` or `ctrl+shift+t`.
    pub async fn key(&self, key: impl Into<String>) -> Result<()> {
        self.input(&[DesktopAction::Key { key: key.into() }]).await
    }

    /// Scroll by wheel notches. Down and right are positive.
    pub async fn scroll(&self, dy: i32, dx: i32) -> Result<()> {
        self.input(&[DesktopAction::Scroll { dx, dy }]).await
    }

    /// The text on the sandbox's clipboard.
    pub async fn clipboard(&self) -> Result<String> {
        let text = self.0.node_bytes("/v1/desktop/clipboard").await?;
        String::from_utf8(text).map_err(|_| Error::new("invalid_response", "the clipboard is not text"))
    }

    /// Put text on the sandbox's clipboard, for the next paste there.
    pub async fn set_clipboard(&self, text: impl Into<String>) -> Result<()> {
        self.input(&[DesktopAction::Clipboard { text: text.into() }]).await
    }
}

impl fmt::Debug for Desktop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Desktop")
            .field("sandbox", &self.0.name)
            .finish_non_exhaustive()
    }
}
