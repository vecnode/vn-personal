//! The MCP tools this application exposes, as data.
//!
//! The server in `vnp-host` and the page in `vnp-ui` both read this list, so the count
//! the window shows and the tools an MCP client sees cannot disagree.

use crate::state::McpTool;

/// Every tool, in the order the page lists them.
pub const TOOLS: &[McpTool] = &[
    McpTool {
        name: "list_apps",
        description: "List the Dockerized applications by name.",
        approval: false,
    },
    McpTool {
        name: "open_app",
        description: "Build or pull an application's image, start its container and wait for it.",
        approval: false,
    },
    McpTool {
        name: "stop_app",
        description: "Stop one application's container.",
        approval: true,
    },
    McpTool {
        name: "restart_app",
        description: "Stop and start one application in a single call.",
        approval: true,
    },
    McpTool {
        name: "docker_list_containers",
        description: "List every container docker knows, running or not.",
        approval: false,
    },
    McpTool {
        name: "docker_container_logs",
        description: "Tail a container's logs, or search them with a regular expression.",
        approval: false,
    },
    McpTool {
        name: "docker_check",
        description: "Report whether the daemon answers and how many containers and images exist.",
        approval: false,
    },
    McpTool {
        name: "docker_stop_all",
        description: "Stop every running container on the host.",
        approval: true,
    },
    McpTool {
        name: "docker_remove_containers",
        description: "Stop and permanently remove every container on the host.",
        approval: true,
    },
    McpTool {
        name: "docker_remove_images",
        description: "Permanently remove every docker image on the host.",
        approval: true,
    },
    McpTool {
        name: "docker_disk_usage",
        description: "Report the space images, containers and build cache use.",
        approval: false,
    },
    McpTool {
        name: "system_list_processes",
        description: "List the host's processes, optionally filtered by name or path.",
        approval: false,
    },
];

/// How many tools the server exposes.
pub const TOOL_COUNT: usize = TOOLS.len();

/// Whether a tool needs the person's approval before it acts.
#[must_use]
pub fn requires_approval(name: &str) -> bool {
    TOOLS
        .iter()
        .find(|tool| tool.name == name)
        .is_some_and(|tool| tool.approval)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_approval_is_a_destructive_tool() {
        let gated: Vec<&str> = TOOLS
            .iter()
            .filter(|tool| tool.approval)
            .map(|tool| tool.name)
            .collect();
        assert_eq!(
            gated,
            vec![
                "stop_app",
                "restart_app",
                "docker_stop_all",
                "docker_remove_containers",
                "docker_remove_images"
            ]
        );
    }

    #[test]
    fn the_count_is_twelve() {
        assert_eq!(TOOL_COUNT, 12);
        assert!(requires_approval("docker_remove_images"));
        assert!(!requires_approval("list_apps"));
    }
}
