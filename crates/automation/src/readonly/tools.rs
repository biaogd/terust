//! Optional host-specific grants. No caller-supplied global flags, environments,
//! contexts, alternate daemons or arbitrary output templates.
use super::{
    ENV,
    Review::{self, Unknown, Write},
    count, name, quote,
};
use terust_vault::mcp::Policy;

fn argv(prefix: &str, args: &[&str]) -> String {
    let mut out = prefix.to_owned();
    for arg in args {
        out.push(' ');
        out.push_str(&quote(arg));
    }
    out
}

fn log_tail(args: &[&str]) -> Option<u32> {
    let n = match args {
        ["--tail", n, target] | [target, "--tail", n] if name(target) => *n,
        [opt, target] if name(target) => opt.strip_prefix("--tail=")?,
        [target, opt] if name(target) => opt.strip_prefix("--tail=")?,
        _ => return None,
    };
    n.parse().ok().filter(|_| count(n))
}

pub(super) fn compile(p: &Policy, cmd: &str, args: &[&str]) -> Result<String, Review> {
    let q = &p.queries;
    match (cmd, args) {
        (
            "docker",
            [
                "restart" | "rm" | "pull" | "start" | "stop" | "run" | "push" | "kill",
                ..,
            ]
            | ["compose", "up" | "down" | "restart", ..],
        )
        | (
            "git",
            [
                "fetch" | "pull" | "checkout" | "push" | "reset" | "commit" | "add",
                ..,
            ],
        )
        | (
            "kubectl",
            ["apply" | "delete" | "create" | "patch" | "scale", ..] | ["rollout", "restart", ..],
        ) => Err(Write),
        ("docker", _) if q.docker => {
            match args {
                ["ps" | "images", opts @ ..]
                    if opts.iter().all(|s| {
                        matches!(
                            *s,
                            "-a" | "--all" | "-q" | "--quiet" | "--no-trunc" | "--digests"
                        )
                    }) => {}
                ["version" | "info"] | ["stats", "--no-stream"] => {}
                ["stats", "--no-stream", target] if name(target) => {}
                ["logs", opts @ ..] if q.docker_logs && log_tail(opts).is_some() => {}
                [
                    "inspect",
                    "--format",
                    "{{.State.Status}}" | "{{.State.Running}}" | "{{.State.Pid}}"
                    | "{{.RestartCount}}" | "{{.Name}}" | "{{.Id}}",
                    target,
                ] if name(target) => {}
                _ => return Err(Unknown),
            }
            Ok(argv(
                &format!(
                    "{ENV} docker --config /etc/terust/docker --host unix:///var/run/docker.sock"
                ),
                args,
            ))
        }
        ("kubectl", _) => {
            let k = q.kubernetes.as_ref().ok_or(Unknown)?;
            let mut words = Vec::new();
            let mut iter = args.iter().copied();
            while let Some(arg) = iter.next() {
                match arg {
                    "-n" | "--namespace" if iter.next() == Some(k.namespace.as_str()) => {}
                    "--context" if iter.next() == Some(k.context.as_str()) => {}
                    _ if arg.strip_prefix("--namespace=") == Some(&k.namespace) => {}
                    _ if arg.strip_prefix("--context=") == Some(&k.context) => {}
                    _ => words.push(arg),
                }
            }
            match words.as_slice() {
                [
                    "get",
                    "pods" | "pod" | "po" | "services" | "svc" | "deployments" | "deploy",
                    rest @ ..,
                ] if matches!(rest, [] | ["-o", "wide"])
                    || matches!(rest, [target] if name(target)) => {}
                ["logs", opts @ ..] if k.logs && log_tail(opts).is_some() => {}
                _ => return Err(Unknown),
            }
            let pinned = argv(
                &format!(
                    "{ENV} kubectl --kubeconfig=/etc/terust/kubeconfig --cache-dir=/dev/null --request-timeout=20s"
                ),
                &["--context", &k.context, "--namespace", &k.namespace],
            );
            Ok(argv(&pinned, &words))
        }
        ("git", _) if q.git && p.files != terust_vault::mcp::Files::Disabled => git(&p.root, args),
        _ => Err(Unknown),
    }
}

// Normalize additional read-only forms, then apply the same tool/log grants,
// target pinning and argument validation as for a built-in query.
pub(super) fn review(
    policy: &Policy,
    cmd: &str,
    args: &[&str],
) -> Result<(String, String), Review> {
    let (args, template) = match (cmd, args) {
        ("docker", ["container", "ls", opts @ ..]) => (
            [&["ps"], opts].concat(),
            format!("docker {}", args.join(" ")),
        ),
        ("docker", ["image", "ls", opts @ ..]) => (
            [&["images"], opts].concat(),
            format!("docker {}", args.join(" ")),
        ),
        ("docker", ["container", "logs", opts @ ..]) => (
            [&["logs"], opts].concat(),
            format!(
                "docker container logs --tail {} CONTAINER",
                log_tail(opts).ok_or(Unknown)?
            ),
        ),
        ("git", ["log", opt] | ["log", "--oneline", opt] | ["log", opt, "--oneline"]) => {
            let n = opt
                .strip_prefix("--max-count=")
                .or_else(|| opt.strip_prefix("-n"))
                .or_else(|| opt.strip_prefix('-'))
                .filter(|s| count(s))
                .ok_or(Unknown)?;
            if args.len() == 3 {
                (
                    vec!["log", "--oneline", "-n", n],
                    format!("git log --oneline -n {n}"),
                )
            } else {
                (vec!["log", "-n", n], format!("git log -n {n}"))
            }
        }
        ("kubectl", ["get", resource, "--output=wide"] | ["get", resource, "--output", "wide"]) => {
            (
                vec!["get", *resource, "-o", "wide"],
                format!("kubectl get {resource} -o wide"),
            )
        }
        _ => return Err(Unknown),
    };
    Ok((compile(policy, cmd, &args)?, template))
}

fn git(root: &str, args: &[&str]) -> Result<String, Review> {
    let root = root.trim_end_matches('/');
    if root.is_empty() || !root.starts_with('/') || root.split('/').any(|s| matches!(s, "." | ".."))
    {
        return Err(Unknown);
    }
    let args = match args {
        ["-C", dir, rest @ ..] if dir.trim_end_matches('/') == root => rest,
        _ => args,
    };
    let args = match args {
        ["status"]
        | ["status", "--short" | "-s" | "--porcelain"]
        | ["branch", "--show-current"]
        | ["rev-parse", "HEAD"] => args,
        ["log", "-n", n] | ["log", "--oneline", "-n", n] | ["log", "-n", n, "--oneline"]
            if count(n) =>
        {
            args
        }
        ["diff", "--stat"] => &[
            "diff",
            "--stat",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=all",
            "--",
        ],
        ["show", "--stat"] => &[
            "show",
            "--stat",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=all",
            "HEAD",
            "--",
        ],
        _ => return Err(Unknown),
    };
    // Opt-in is specifically for a trusted checkout. No parent discovery,
    // worktree indirection, system/global config, hooks, pager or lazy fetch.
    let dir = quote(root);
    let git = format!(
        "{ENV} GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL=none git --git-dir=.git --work-tree=. --no-pager --no-optional-locks --no-replace-objects -c core.hooksPath=/dev/null -c core.fsmonitor=false -c submodule.recurse=false -c diff.ignoreSubmodules=all -c log.showSignature=false"
    );
    let mut query = argv(&git, args);
    if args[0] == "status" {
        query.push_str(" --ignore-submodules=all");
    }
    // Reject includes, external filters and unfamiliar local configuration.
    // Check the exit code explicitly so a broken config or missing grep fails closed.
    let allowed = r"^(core\.(repositoryformatversion|filemode|bare|logallrefupdates|ignorecase|precomposeunicode|autocrlf|symlinks)|remote\.[a-zA-Z0-9._/-]+\.(url|fetch)|branch\.[a-zA-Z0-9._/-]+\.(remote|merge)|user\.(name|email))?$";
    Ok(format!(
        r#"( cd -P {dir} && [ "$(pwd -P)" = {dir} ] && [ -d .git ] && [ ! -L .git ] && [ ! -e .git/commondir ] && [ -f .git/config ] && [ ! -L .git/config ] && names=$({git} config --local --no-includes --name-only --list) && ( if printf '%s\n' "$names" | {ENV} grep -Eiv '{allowed}' >/dev/null; then exit 125; else [ "$?" = 1 ]; fi ) && {query} )"#
    ))
}
