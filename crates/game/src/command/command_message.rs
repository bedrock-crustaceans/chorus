use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandMessage {
    Raw(String),
    Translated { key: String, parameters: Vec<String>, console_text: String },
}

impl CommandMessage {
    pub fn translated(key: impl Into<String>, parameters: Vec<String>, console_text: impl Into<String>) -> Self {
        Self::Translated {
            key: key.into(),
            parameters,
            console_text: console_text.into(),
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Self::Raw(text) => text,
            Self::Translated { console_text, .. } => console_text,
        }
    }
}

impl fmt::Display for CommandMessage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}

impl From<String> for CommandMessage {
    fn from(text: String) -> Self {
        Self::Raw(text)
    }
}

impl From<&str> for CommandMessage {
    fn from(text: &str) -> Self {
        Self::Raw(text.to_owned())
    }
}
