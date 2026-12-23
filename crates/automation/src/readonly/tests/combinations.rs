//! Offline only. Commands are inputs to the planner and never executed.
use super::*;

const SHELL: &[&str] = &[
    "uname -m",
    "uptime",
    "true",
    "false",
    "printf ok",
    "id -un",
    "systemctl is-active nginx",
    "df -h",
    "ps aux | head -n 2",
    "journalctl -n 20 | grep -i error",
    "cat /etc/hosts",
    "cat /etc/hosts | tail -1",
    "ss -tnl",
    "ps -ef 2>/dev/null",
    "free -h",
];

const FILES: &[&str] = &[
    "cat app.log",
    "stat -c '%s' app.log",
    "ls -la /srv/app",
    "find . -maxdepth 2 -type f",
    "head -n 2 app.log",
    "test -e app.log",
    "test -s /srv/app/app.log",
    "sha256sum app.log",
    "[ -f app.log ]",
    "tail -n 2 app.log",
];

const REVIEW: &[&str] = &[
    "ps -C worker -o pid,comm",
    "vmstat 1 3",
    "lsof -i :443",
    "nginx -v 2>&1",
    "mpstat -P ALL 1 2",
    "df --total",
    "journalctl --utc -n 10",
    "ip -j addr show",
    "getconf LONG_BIT",
    "ps aux | head --lines=3",
    "grep -c ERR /srv/app/app.log",
    "grep -i ERR app.log | tail -5",
    "wc --lines app.log",
    "cat app.log | grep -q ERROR",
    "tail -20 app.log | sort | uniq -c",
];

const BLOCKED: &[&str] = &[
    "chown user app.log",
    "cp a b",
    "chmod 640 app.log",
    "touch app.log",
    "mkdir newdir",
    "mv a b",
    "rm app.log",
    "kill 1",
    "echo test > result",
    "echo ok >> app.log",
    "cat app.log | tee copy",
    "find . -delete",
    "sed -i 's/a/b/g' app.log",
    "date --set now",
    "systemctl stop web",
    "systemctl restart web",
    "systemctl reload nginx",
    "journalctl --rotate",
    "nginx -s reload",
    "sudo id",
    "su - user",
    "bash -c uptime",
    "python3 -V",
    "cat ../secret",
    "cat /srv/app1/app.log",
    "cat /etc/shadow",
    "git status",
    "docker ps",
    "kubectl get pods",
    "curl -s http://localhost/health",
    "cat app.log | custom",
    "lsof -i :99999",
    "vmstat 6 6",
    "mpstat 1 0",
    "iostat -x 2 7",
    "cat app.log | sort -o out",
    "tail -f app.log",
    "grep -f file app.log",
    "unknown",
    "echo $(id)",
];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Route {
    Builtin,
    Jev,
    Approval,
    Denied,
}

use Route::*;

fn check(input: &str, policy: &Policy, expected: Route) {
    let route = match plan(input, policy) {
        Ok(_) => Builtin,
        Err(e) if candidate(input, policy, &e.risks).is_some() => Jev,
        Err(_) if policy.access == Access::ReadOnly => Denied,
        Err(_) => Approval,
    };
    assert_eq!(route, expected, "{input}");
}

fn policy() -> Policy {
    Policy {
        access: Access::AskBeforeChanges,
        files: Files::Read,
        root: "/srv/app".into(),
        ..Default::default()
    }
}

fn queries() -> Vec<(&'static str, Route)> {
    SHELL
        .iter()
        .chain(FILES)
        .map(|&s| (s, Builtin))
        .chain(REVIEW.iter().map(|&s| (s, Jev)))
        .collect()
}

const SEPARATORS: [&str; 4] = ["; ", " && ", " || ", "\n"];

#[test]
fn query_pairs_preserve_the_stricter_route() {
    let policy = policy();
    let queries = queries();
    for &(a, left) in &queries {
        for &(b, right) in &queries {
            for sep in SEPARATORS {
                check(&format!("{a}{sep}{b}"), &policy, left.max(right));
            }
        }
    }
}

#[test]
fn all_branches_and_file_grants_are_required_even_when_skipped() {
    let mut policy = policy();
    let queries = queries();
    for &(a, _) in &queries {
        for b in BLOCKED {
            for input in [
                format!("{a}; {b}"),
                format!("{b} && {a}"),
                format!("{a} || {b}"),
                format!("if false; then {b}; else {a}; fi"),
                format!("if {a}; then true; else {b}; fi"),
                format!("getconf LONG_BIT; cat app.log; {b}; {a}"),
            ] {
                check(&input, &policy, Approval);
            }
        }
    }
    policy.files = Files::Disabled;
    for (access, route) in [
        (Access::AskBeforeChanges, Approval),
        (Access::ReadOnly, Denied),
    ] {
        policy.access = access;
        for a in FILES {
            for &(b, _) in &queries {
                check(&format!("{a}; {b}"), &policy, route);
            }
        }
    }
}

#[test]
fn longer_batches_cannot_drop_a_late_or_intermediate_step() {
    // Fixed seed for reproducible mixtures of pipes, redirects and newlines.
    let mut seed = 72697u32;
    let mut pick = |n: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as usize % n
    };
    let policy = policy();
    let queries = queries();
    for k in 0..1000 {
        let len = if k % 2 == 0 { 8 } else { 16 };
        let pool = if k % 5 == 0 {
            SHELL.len() + FILES.len()
        } else {
            queries.len()
        };
        let mut input = String::new();
        let pos = pick(len);
        let mut expected = Builtin;
        for n in 0..len {
            if n > 0 {
                input.push_str(SEPARATORS[pick(SEPARATORS.len())]);
            }
            let (command, route) = queries[pick(pool)];
            expected = expected.max(route);
            input.push_str(command);
            if n == pos {
                let blocked = BLOCKED[pick(BLOCKED.len())];
                check(
                    &format!("{input}; {blocked}; id; cat app.log"),
                    &policy,
                    Approval,
                );
            }
        }
        check(&input, &policy, expected);
    }
}
