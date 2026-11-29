use crate::config::PermissionConfig;
use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use tracing::warn;

pub const PERMISSIONS_PATH: &str = "permissions.toml";
pub const DEFAULT_GROUP: &str = "default";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeRule {
    pattern: String,
    allow: bool,
}

impl NodeRule {
    pub fn allow(pattern: &str) -> Self {
        Self {
            pattern: pattern.trim().to_ascii_lowercase(),
            allow: true,
        }
    }

    pub fn deny(pattern: &str) -> Self {
        Self {
            pattern: pattern.trim().to_ascii_lowercase(),
            allow: false,
        }
    }

    pub fn parse(text: &str) -> Self {
        match text.trim().strip_prefix('-') {
            Some(pattern) => Self::deny(pattern),
            None => Self::allow(text),
        }
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    pub fn is_allow(&self) -> bool {
        self.allow
    }

    fn specificity(&self, node: &str) -> Option<usize> {
        if self.pattern == "*" {
            return Some(0);
        }
        match self.pattern.strip_suffix(".*") {
            Some(prefix) => (node.len() > prefix.len() && node.starts_with(prefix) && node.as_bytes()[prefix.len()] == b'.').then(|| prefix.split('.').count()),
            None => (self.pattern == node).then(|| self.pattern.split('.').count() + 1),
        }
    }
}

pub fn resolve_node<'a>(rules: impl IntoIterator<Item = &'a NodeRule>, node: &str) -> Option<bool> {
    let node = node.to_ascii_lowercase();
    let mut best: Option<(usize, bool)> = None;
    for rule in rules {
        let Some(specificity) = rule.specificity(&node) else { continue };
        best = match best {
            Some((current, _)) if specificity < current => best,
            Some((current, allow)) if specificity == current => Some((current, allow && rule.allow)),
            _ => Some((specificity, rule.allow)),
        };
    }
    best.map(|(_, allow)| allow)
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Subject {
    pub nodes: Vec<String>,
    pub groups: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
struct PermissionStore {
    players: BTreeMap<String, Subject>,
}

#[derive(Resource, Default, Debug)]
pub struct Permissions {
    groups: BTreeMap<String, Vec<NodeRule>>,
    configured: BTreeMap<String, Subject>,
    stored: BTreeMap<String, Subject>,
    path: Option<PathBuf>,
}

impl Permissions {
    pub fn from_config(config: &PermissionConfig) -> Self {
        let groups = config
            .groups
            .iter()
            .map(|(name, nodes)| (name.to_ascii_lowercase(), nodes.iter().map(|node| NodeRule::parse(node)).collect()))
            .collect();
        let configured = config
            .players
            .iter()
            .filter_map(|(player, permission)| Some((player.to_ascii_lowercase(), permission.subject()?)))
            .collect();
        Self {
            groups,
            configured,
            ..Self::default()
        }
    }

    pub fn load_from(mut self, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<PermissionStore>(&text) {
                Ok(store) => self.stored = store.players.into_iter().map(|(player, subject)| (player.to_ascii_lowercase(), subject)).collect(),
                Err(err) => warn!("could not parse {}: {err}", path.display()),
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => warn!("could not read {}: {err}", path.display()),
        }
        self.path = Some(path);
        self
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn has_group(&self, group: &str) -> bool {
        group.eq_ignore_ascii_case(DEFAULT_GROUP) || self.groups.contains_key(&group.to_ascii_lowercase())
    }

    pub fn group_names(&self) -> impl Iterator<Item = &str> {
        self.groups.keys().map(String::as_str)
    }

    fn subjects(&self, name: &str, xuid: &str) -> Vec<&Subject> {
        let mut keys = vec![name.to_ascii_lowercase()];
        if !xuid.is_empty() {
            keys.push(xuid.to_owned());
        }
        keys.iter().flat_map(|key| [self.configured.get(key), self.stored.get(key)]).flatten().collect()
    }

    pub fn groups_of(&self, name: &str, xuid: &str) -> Vec<String> {
        let mut groups: Vec<String> = self
            .subjects(name, xuid)
            .into_iter()
            .flat_map(|subject| subject.groups.iter().map(|group| group.to_ascii_lowercase()))
            .collect();
        groups.sort();
        groups.dedup();
        groups
    }

    pub fn nodes_of(&self, name: &str, xuid: &str) -> Vec<String> {
        self.subjects(name, xuid).into_iter().flat_map(|subject| subject.nodes.iter().cloned()).collect()
    }

    pub fn resolve(&self, name: &str, xuid: &str, node: &str) -> Option<bool> {
        let mut rules: Vec<NodeRule> = self.groups.get(DEFAULT_GROUP).into_iter().flatten().cloned().collect();
        for subject in self.subjects(name, xuid) {
            for group in &subject.groups {
                rules.extend(self.groups.get(&group.to_ascii_lowercase()).into_iter().flatten().cloned());
            }
            rules.extend(subject.nodes.iter().map(|node| NodeRule::parse(node)));
        }
        resolve_node(&rules, node)
    }

    pub fn grant(&mut self, player: &str, node: &str) -> io::Result<()> {
        self.set_rule(player, NodeRule::allow(node))
    }

    pub fn revoke(&mut self, player: &str, node: &str) -> io::Result<()> {
        self.set_rule(player, NodeRule::deny(node))
    }

    fn set_rule(&mut self, player: &str, rule: NodeRule) -> io::Result<()> {
        let pattern = rule.pattern();
        if pattern.is_empty() || pattern.starts_with('-') {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "a node must not be empty or start with '-'"));
        }
        let key = player.to_ascii_lowercase();
        let previous = self.stored.get(&key).cloned();
        let subject = self.stored.entry(key.clone()).or_default();
        subject.nodes.retain(|existing| NodeRule::parse(existing).pattern() != rule.pattern());
        subject.nodes.push(if rule.is_allow() { rule.pattern().to_owned() } else { format!("-{}", rule.pattern()) });
        self.save_or_restore(key, previous)
    }

    fn save_or_restore(&mut self, key: String, previous: Option<Subject>) -> io::Result<()> {
        let saved = self.save();
        if saved.is_err() {
            match previous {
                Some(previous) => self.stored.insert(key, previous),
                None => self.stored.remove(&key),
            };
        }
        saved
    }

    pub fn add_group(&mut self, player: &str, group: &str) -> Result<bool, String> {
        if !self.has_group(group) {
            return Err(format!("unknown group {group}"));
        }
        let group = group.to_ascii_lowercase();
        let key = player.to_ascii_lowercase();
        let previous = self.stored.get(&key).cloned();
        let subject = self.stored.entry(key.clone()).or_default();
        if subject.groups.contains(&group) {
            return Ok(false);
        }
        subject.groups.push(group);
        self.save_or_restore(key, previous).map_err(|err| err.to_string())?;
        Ok(true)
    }

    pub fn remove_group(&mut self, player: &str, group: &str) -> Result<bool, String> {
        let group = group.to_ascii_lowercase();
        let key = player.to_ascii_lowercase();
        let previous = self.stored.get(&key).cloned();
        let Some(subject) = self.stored.get_mut(&key) else { return Ok(false) };
        let before = subject.groups.len();
        subject.groups.retain(|existing| *existing != group);
        if subject.groups.len() == before {
            return Ok(false);
        }
        self.save_or_restore(key, previous).map_err(|err| err.to_string())?;
        Ok(true)
    }

    pub fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let store = PermissionStore {
            players: self
                .stored
                .iter()
                .filter(|(_, subject)| **subject != Subject::default())
                .map(|(player, subject)| (player.clone(), subject.clone()))
                .collect(),
        };
        let text = toml::to_string(&store).map_err(io::Error::other)?;
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = PathBuf::from(temporary);
        fs::write(&temporary, text)?;
        fs::rename(&temporary, path).inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PlayerPermission;
    use crate::permission::PermissionLevel;

    fn parse(text: &str) -> PermissionConfig {
        let mut table: toml::Table = toml::from_str(text).unwrap();
        match table.remove("permissions") {
            Some(section) => section.try_into().unwrap(),
            None => PermissionConfig::default(),
        }
    }

    fn permissions(text: &str) -> Permissions {
        Permissions::from_config(&parse(text))
    }

    #[test]
    fn wildcards_match_by_segment() {
        let rules = [NodeRule::allow("chorus.command.*")];

        assert_eq!(resolve_node(&rules, "chorus.command.tp"), Some(true));
        assert_eq!(resolve_node(&rules, "chorus.command"), None);
        assert_eq!(resolve_node(&rules, "chorus.commandx.tp"), None);
        assert_eq!(resolve_node(&[NodeRule::allow("*")], "anything.at.all"), Some(true));
    }

    #[test]
    fn more_specific_rules_win_and_deny_wins_ties() {
        let rules = [NodeRule::allow("*"), NodeRule::deny("chorus.command.*"), NodeRule::allow("chorus.command.tp")];

        assert_eq!(resolve_node(&rules, "chorus.command.tp"), Some(true));
        assert_eq!(resolve_node(&rules, "chorus.command.kill"), Some(false));
        assert_eq!(resolve_node(&rules, "other"), Some(true));

        let tie = [NodeRule::allow("chorus.command.tp"), NodeRule::deny("chorus.command.tp")];
        assert_eq!(resolve_node(&tie, "chorus.command.tp"), Some(false));
    }

    #[test]
    fn groups_and_the_default_group_apply() {
        let permissions = permissions(
            "[permissions.groups]
default = [\"chorus.command.ping\"]
builders = [\"chorus.command.tp\", \"-chorus.command.kill\"]
moderators = [\"chorus.command.*\"]

[permissions.players]
Steve = { groups = [\"builders\", \"moderators\"], nodes = [\"chorus.command.help\"] }",
        );

        assert_eq!(permissions.resolve("Steve", "", "chorus.command.ping"), Some(true));
        assert_eq!(permissions.resolve("steve", "", "chorus.command.tp"), Some(true));
        assert_eq!(permissions.resolve("Steve", "", "chorus.command.kill"), Some(false));
        assert_eq!(permissions.resolve("Steve", "", "chorus.command.stop"), Some(true));
        assert_eq!(permissions.resolve("Alex", "", "chorus.command.ping"), Some(true));
        assert_eq!(permissions.resolve("Alex", "", "chorus.command.tp"), None);
    }

    #[test]
    fn players_resolve_by_xuid() {
        let permissions = permissions(
            "[permissions.players]
2535400000000000 = { nodes = [\"-chorus.command.tp\"] }",
        );

        assert_eq!(permissions.resolve("Anyone", "2535400000000000", "chorus.command.tp"), Some(false));
        assert_eq!(permissions.resolve("Anyone", "", "chorus.command.tp"), None);
    }

    #[test]
    fn grants_override_earlier_entries_for_the_same_node() {
        let mut permissions = permissions("");
        permissions.grant("Steve", "chorus.command.tp").unwrap();
        assert_eq!(permissions.resolve("steve", "", "chorus.command.tp"), Some(true));

        permissions.revoke("Steve", "chorus.command.tp").unwrap();
        assert_eq!(permissions.resolve("steve", "", "chorus.command.tp"), Some(false));
        assert_eq!(permissions.nodes_of("Steve", ""), ["-chorus.command.tp"]);
    }

    #[test]
    fn dashed_and_empty_nodes_are_rejected() {
        let mut permissions = permissions("");
        assert!(permissions.grant("Steve", "-chorus.command.tp").is_err());
        assert!(permissions.revoke("Steve", "-x").is_err());
        assert!(permissions.grant("Steve", "").is_err());
        assert!(permissions.nodes_of("Steve", "").is_empty());
    }

    #[test]
    fn a_failed_save_leaves_the_grant_unapplied() {
        let blocked = std::env::temp_dir().join(format!("chorus-permissions-blocked-{}", std::process::id()));
        let _ = fs::remove_dir_all(&blocked);
        fs::create_dir_all(&blocked).unwrap();
        let mut permissions = permissions("").load_from(&blocked);
        assert!(permissions.grant("Steve", "chorus.command.tp").is_err());
        assert!(permissions.nodes_of("Steve", "").is_empty());
        assert!(permissions.add_group("Steve", "default").is_err());
        assert!(permissions.groups_of("Steve", "").is_empty());
        let _ = fs::remove_dir_all(&blocked);
    }

    #[test]
    fn a_config_deny_of_the_same_node_still_wins_over_a_grant() {
        let mut permissions = permissions(
            "[permissions.players]
Steve = { nodes = [\"-chorus.command.tp\"] }",
        );
        permissions.grant("Steve", "chorus.command.tp").unwrap();
        assert_eq!(permissions.resolve("Steve", "", "chorus.command.tp"), Some(false));
    }

    #[test]
    fn groups_must_exist_to_be_added() {
        let mut permissions = permissions("[permissions.groups]\nbuilders = [\"chorus.command.tp\"]");

        assert!(permissions.add_group("Steve", "nope").is_err());
        assert_eq!(permissions.add_group("Steve", "builders"), Ok(true));
        assert_eq!(permissions.add_group("Steve", "builders"), Ok(false));
        assert_eq!(permissions.resolve("Steve", "", "chorus.command.tp"), Some(true));
        assert_eq!(permissions.remove_group("Steve", "builders"), Ok(true));
        assert_eq!(permissions.resolve("Steve", "", "chorus.command.tp"), None);
    }

    #[test]
    fn stored_grants_round_trip_through_the_file() {
        let path = std::env::temp_dir().join(format!("chorus-permissions-{}.toml", std::process::id()));
        let _ = fs::remove_file(&path);

        let mut permissions = permissions("[permissions.groups]\nbuilders = [\"chorus.command.tp\"]").load_from(&path);
        permissions.grant("Steve", "chorus.command.kill").unwrap();
        permissions.add_group("Steve", "builders").unwrap();

        let reloaded = Permissions::from_config(&PermissionConfig::default()).load_from(&path);
        assert_eq!(reloaded.nodes_of("steve", ""), ["chorus.command.kill"]);
        assert_eq!(reloaded.groups_of("steve", ""), ["builders"]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn plain_levels_still_parse() {
        let config = parse("[permissions]\ndefault = \"member\"\n[permissions.players]\nSteve = \"operator\"\nAlex = { level = \"admin\" }");

        assert_eq!(config.level_of("steve", ""), PermissionLevel::Operator);
        assert_eq!(config.level_of("Alex", ""), PermissionLevel::Admin);
        assert_eq!(config.level_of("Other", ""), PermissionLevel::Member);
        assert!(matches!(config.players["Steve"], PlayerPermission::Level(PermissionLevel::Operator)));
    }

    #[test]
    fn the_new_keys_are_optional() {
        let config = parse("[permissions]\ndefault = \"operator\"");

        assert!(config.groups.is_empty());
        assert!(config.players.is_empty());
        assert_eq!(config.default, PermissionLevel::Operator);
        assert!(toml::from_str::<PermissionConfig>(&toml::to_string(&PermissionConfig::default()).unwrap()).is_ok());
    }
}
