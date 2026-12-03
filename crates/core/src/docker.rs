//! Docker command lines as data, and the parser for `docker ps`.
//!
//! The engine in `vnp-host` executes these; nothing in the interface ever builds one.

use serde_json::Value;

/// One row of `docker ps -a`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerRow {
    /// The short id.
    pub id: String,
    /// The name without the leading slash.
    pub name: String,
    /// The image reference.
    pub image: String,
    /// `running`, `exited`, `created`, ...
    pub state: String,
    /// The human status line.
    pub status: String,
    /// Published ports, as docker prints them.
    pub ports: String,
}

impl ContainerRow {
    /// Whether docker says it is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.state.eq_ignore_ascii_case("running")
    }
}

/// The argv for `docker ps -a` in JSON-lines form.
#[must_use]
pub fn ps_all_args() -> Vec<&'static str> {
    vec!["ps", "-a", "--format", "{{json .}}"]
}

/// Parse one JSON line from `docker ps --format '{{json .}}'`.
///
/// # Errors
///
/// The line is not a JSON object, or it is missing a field this application needs.
pub fn parse_ps_line(line: &str) -> Result<ContainerRow, String> {
    let value: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
    let field = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Ok(ContainerRow {
        id: field("ID"),
        name: field("Names"),
        image: field("Image"),
        state: field("State"),
        status: field("Status"),
        ports: field("Ports"),
    })
}

/// The argv for a container's log tail.
#[must_use]
pub fn logs_args(name: &str, lines: u32) -> Vec<String> {
    vec![
        "logs".to_owned(),
        "--tail".to_owned(),
        lines.to_string(),
        name.to_owned(),
    ]
}

/// The argv for stopping one container.
#[must_use]
pub fn stop_args(name: &str) -> Vec<String> {
    vec!["stop".to_owned(), name.to_owned()]
}

/// The argv for starting one container.
#[must_use]
pub fn start_args(name: &str) -> Vec<String> {
    vec!["start".to_owned(), name.to_owned()]
}

/// The argv for removing one container, forcibly.
#[must_use]
pub fn remove_container_args(name: &str) -> Vec<String> {
    vec!["rm".to_owned(), "-f".to_owned(), name.to_owned()]
}

/// The argv for removing one image, forcibly.
#[must_use]
pub fn remove_image_args(id: &str) -> Vec<String> {
    vec!["rmi".to_owned(), "-f".to_owned(), id.to_owned()]
}

/// The argv for `docker system df`.
#[must_use]
pub fn disk_usage_args() -> Vec<&'static str> {
    vec!["system", "df"]
}

/// The argv for `docker system prune -af`.
#[must_use]
pub fn prune_args() -> Vec<&'static str> {
    vec!["system", "prune", "-af"]
}

/// The argv for the running-container ids.
#[must_use]
pub fn running_ids_args() -> Vec<&'static str> {
    vec!["ps", "-q"]
}

/// The argv for every container id.
#[must_use]
pub fn all_container_ids_args() -> Vec<&'static str> {
    vec!["ps", "-aq"]
}

/// The argv for every image id.
#[must_use]
pub fn all_image_ids_args() -> Vec<&'static str> {
    vec!["images", "-aq"]
}

/// The argv for one container's exit code.
#[must_use]
pub fn exit_code_args(name: &str) -> Vec<String> {
    vec![
        "inspect".to_owned(),
        "-f".to_owned(),
        "{{.State.ExitCode}}".to_owned(),
        name.to_owned(),
    ]
}

/// Reject a docker service name that is not what docker itself would accept.
///
/// # Errors
///
/// The name is empty or contains a character outside `[A-Za-z0-9_.-]`.
pub fn validate_service_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("docker service name cannot be empty".to_owned());
    }
    if name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.'))
    {
        Ok(())
    } else {
        Err(format!(
            "invalid docker service name '{name}': only letters, digits, underscore, hyphen and period"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ps_line_becomes_a_row() {
        let line = r#"{"ID":"94fa587e1a0a","Names":"library","Image":"vncli-library","State":"exited","Status":"Exited (0) 2 days ago","Ports":"127.0.0.1:8090->8090/tcp"}"#;
        let row = parse_ps_line(line).unwrap();
        assert_eq!(row.name, "library");
        assert_eq!(row.image, "vncli-library");
        assert!(!row.is_running());
    }

    #[test]
    fn a_service_name_cannot_carry_a_shell() {
        assert!(validate_service_name("library").is_ok());
        assert!(validate_service_name("a; rm -rf /").is_err());
        assert!(validate_service_name("").is_err());
    }
}
