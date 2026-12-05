#[derive(Default)]
pub struct Completions {
    commands: Vec<CompletionCommand>,
}

pub struct CompletionCommand {
    pub names: Vec<String>,
    pub overloads: Vec<Vec<CompletionParam>>,
}

pub struct CompletionParam {
    pub values: Option<Vec<String>>,
    pub width: Option<usize>,
}

#[derive(Default)]
pub struct Analysis {
    pub start: usize,
    pub candidates: Vec<String>,
}

impl CompletionParam {
    fn accepts(&self, token: &str, partial: bool) -> bool {
        let token = token.to_ascii_lowercase();
        self.values.as_ref().is_none_or(|values| {
            values
                .iter()
                .map(|value| value.to_ascii_lowercase())
                .any(|value| if partial { value.starts_with(&token) } else { value == token })
        })
    }
}

impl Completions {
    pub fn new(commands: Vec<CompletionCommand>) -> Self {
        Self { commands }
    }

    pub fn analyze(&self, line: &str) -> Analysis {
        let body = line.trim_start().trim_start_matches('/');
        let offset = line.len() - body.len();
        let mut tokens: Vec<(usize, &str)> = Vec::new();
        let mut start = None;
        for (index, char) in body.char_indices() {
            match (char.is_whitespace(), start) {
                (true, Some(begin)) => {
                    tokens.push((begin, &body[begin..index]));
                    start = None;
                }
                (false, None) => start = Some(index),
                _ => {}
            }
        }
        let current = match start {
            Some(begin) => (begin, &body[begin..]),
            None => (body.len(), ""),
        };
        let mut analysis = Analysis {
            start: line[..offset + current.0].chars().count(),
            ..Default::default()
        };
        let prefix = current.1.to_ascii_lowercase();

        let Some(&(_, name)) = tokens.first() else {
            analysis.candidates = self
                .commands
                .iter()
                .flat_map(|command| &command.names)
                .filter(|name| name.to_ascii_lowercase().starts_with(&prefix))
                .cloned()
                .collect();
            analysis.candidates.sort();
            analysis.candidates.dedup();
            return analysis;
        };
        let Some(command) = self.commands.iter().find(|command| command.names.iter().any(|known| known.eq_ignore_ascii_case(name))) else {
            return analysis;
        };

        let arguments = &tokens[1..];
        for overload in &command.overloads {
            let Some(position) = Self::current_parameter(overload, arguments, current.1) else { continue };
            if let Some(values) = overload.get(position).and_then(|param| param.values.as_ref()) {
                analysis.candidates.extend(values.iter().filter(|value| value.to_ascii_lowercase().starts_with(&prefix)).cloned());
            }
        }
        analysis.candidates.sort();
        analysis.candidates.dedup();
        analysis
    }

    fn current_parameter(overload: &[CompletionParam], arguments: &[(usize, &str)], partial: &str) -> Option<usize> {
        let mut remaining = arguments;
        for (index, param) in overload.iter().enumerate() {
            let Some(width) = param.width else { return Some(index) };
            if remaining.len() < width {
                let accepted = remaining.iter().all(|(_, token)| param.accepts(token, false)) && param.accepts(partial, true);
                return accepted.then_some(index);
            }
            if !remaining[..width].iter().all(|(_, token)| param.accepts(token, false)) {
                return None;
            }
            remaining = &remaining[width..];
        }
        (remaining.is_empty() && partial.is_empty()).then_some(overload.len())
    }
}
