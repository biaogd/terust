use super::*;
use terust_vault::mcp::{Access, ClusterReads, Files, Policy};

mod combinations;

fn review(input: &str, policy: &Policy) -> Option<(Plan, Vec<String>)> {
    let refusal = plan(input, policy).expect_err(input);
    candidate(input, policy, &refusal.into_risks())
}

#[test]
fn mixed_inspections_are_checked_as_one_unit() {
    let mut p = Policy {
        access: Access::ReadOnly,
        files: Files::Read,
        root: "/srv/app".into(),
        ..Default::default()
    };
    for input in [
        "uname -a; ls -lah /srv/app; free -h",
        "uname -a; cd /srv/app && ls -la; uptime",
        "set -e; cd /srv/app; pwd; uptime; cat app.log; id",
        "log=app.log; ps aux | head -10; tail -n 20 \"$log\"; ss -tln",
        "if systemctl is-active nginx; then cat app.log; else date; fi",
        "if test -f app.log; then uname -m; else df -h; fi",
        "test -e app.log && uptime && cat app.log || echo missing",
        "id 2>/dev/null; stat -c '%s' app.log; uptime",
        "test -f app.log && ps -ef 2>/dev/null | head -1 || cat app.log",
        "cat app.log && id | head -1 2>&1",
    ] {
        assert!(matches!(plan(input, &p), Ok(Plan::Batch(_))), "{input}");
    }
    let combined =
        "uptime; grep -ic private app.log | tail --lines 4; lsof -nP -iTCP:8123 -sTCP:LISTEN";
    assert!(review(combined, &p).is_none());
    p.access = Access::AskBeforeChanges;
    for separator in ["\n", " && ", " || "] {
        let input = format!("tail -20 app.log | sort | uniq -c{separator}nginx -v 2>&1");
        let Some((Plan::Batch(_), templates)) = review(&input, &p) else {
            panic!("{input}");
        };
        assert_eq!(templates, ["tail -n 20 FILE | sort | uniq -c", "nginx -v"]);
    }
    assert!(
        review(
            "if grep -q ERROR app.log; then uptime; else free -h; fi",
            &p
        )
        .is_some()
    );
    assert!(
        review(
            "if [ -f /srv/app/app.log ]; then wc -l app.log; else uptime; fi",
            &p
        )
        .is_some()
    );
    let Some((Plan::Batch(_), checks)) = review(combined, &p) else {
        panic!()
    };
    assert_eq!(
        checks,
        [
            "grep -Fic PATTERN FILE | tail -n 4",
            "lsof -nP -iTCP:PORT -sTCP:LISTEN"
        ]
    );
    for input in [
        "getconf LONG_BIT; cat app.log; sudo id",
        "cat app.log; if false; then systemctl stop ssh; fi",
        "cd /srv/app; uname; tail -f app.log",
        "cd /srv/app; uptime; pwd | head -1",
        "cd /srv/app; ls -lt; uptime",
        "cd /srv/app; uname; ls | head -n 1",
        "id; cat ../private",
        "nginx -v; cat /srv/app2/private",
        "nginx -v; cat app.log | grep x /etc/shadow",
        "ps aux; cat app.log | sh",
        "cat app.log | grep -c ERROR; echo ok > result",
        "test -f app.log && ps -ef 2>out | head -1",
        "tail -20 app.log | sort | uniq -c\nrm app.log",
        "tail -20 app.log | sort | uniq -c || echo x >>app.log",
        "cat app.log && ps aux | head -1 | sort | uniq | head | wc -l",
        "cat app.log && ps aux |& head -1",
        "cat app.log && uptime 2>&1 | sh",
        "vmstat 1 3; cat app.log; docker ps",
        "uptime; cat app.log; git log -1 --oneline",
        "cat app.log; curl -fsS http://localhost/health",
        "ls -lah /srv/app; lsof -i :22; bash -c id",
        "cat app.log; if false; then rm file; fi",
        "getconf LONG_BIT; test -f app.log; printf '%s' $(whoami)",
        "uptime; cat app.log; ls /var/private",
    ] {
        assert!(review(input, &p).is_none(), "{input}");
    }
    assert!(review(&"getconf LONG_BIT; cat app.log;".repeat(17), &p).is_none());
    assert!(review(&"uptime; cat app.log;".repeat(33), &p).is_none());
    p.files = Files::Disabled;
    assert!(review(combined, &p).is_none());
    assert!(review("uname -a; ls -lah /srv/app", &p).is_none());
}

#[test]
fn jev_keeps_validated_options_but_redacts_even_numeric_identifiers() {
    let mut p = Policy {
        access: Access::AskBeforeChanges,
        files: Files::Read,
        root: "/srv/app".into(),
        ..Default::default()
    };
    p.queries.git = true;
    p.queries.docker = true;
    p.queries.docker_logs = true;
    p.queries.kubernetes = Some(ClusterReads {
        context: "private".into(),
        namespace: "private".into(),
        logs: false,
    });
    for (input, expected) in [
        (
            "uptime; vmstat 1 3; ps aux --sort=-etime | head --lines=5",
            "vmstat 1 3\nps aux --sort=-etime | head --lines=5",
        ),
        (
            "mpstat -P ALL 2 4; iostat -xz 1 3",
            "mpstat -P ALL 2 4\niostat -xz 1 3",
        ),
        (
            "ps -p 8123 -o pid,comm --sort=-etime | sort -k2,2nr",
            "ps -p PID -o pid,comm --sort=-etime | sort -k2,2nr",
        ),
        (
            "ps -C 8123 -o pid,comm | grep --ignore-case 8123 | tail --lines 30",
            "ps -C PROCESS -o pid,comm | grep --ignore-case PATTERN | tail --lines 30",
        ),
        (
            "ss -tnp dport = :8123; lsof -t -i UDP:8123",
            "ss -tnp dport = :PORT\nlsof -nPt -iUDP:PORT",
        ),
        (
            "journalctl --unit=private --utc --since=8123 -U 'private' --lines=10",
            "journalctl -u UNIT --utc --since TIME --until TIME --lines=10",
        ),
        (
            "journalctl -u 8123 -n 200 --utc -o short-iso-precise | grep --quiet private",
            "journalctl -u UNIT -n 200 --utc -o short-iso-precise | grep --quiet PATTERN",
        ),
        (
            "systemctl --plain list-dependencies 8123 --no-pager",
            "systemctl --plain list-dependencies UNIT --no-pager",
        ),
        (
            "date -u '+private 8123'; date '+%F %T'",
            "date -u +FORMAT\ndate '+%F %T'",
        ),
        ("lsblk -o NAME,SIZE,TYPE", "lsblk -o NAME,SIZE,TYPE"),
        (
            "head -n 50 /srv/app/8123 | grep -ic 8123",
            "head -n 50 FILE | grep -Fic PATTERN",
        ),
        (
            "git log -5 --oneline; kubectl get pods --output wide",
            "git log --oneline -n 5\nkubectl get pods -o wide",
        ),
        (
            "docker container logs --tail=25 8123",
            "docker container logs --tail 25 CONTAINER",
        ),
        (
            "docker container logs 8123 --tail 25",
            "docker container logs --tail 25 CONTAINER",
        ),
        (
            "docker container ls -a; docker image ls --digests",
            "docker container ls -a\ndocker image ls --digests",
        ),
    ] {
        let (_, templates) = review(input, &p).unwrap_or_else(|| panic!("{input}"));
        assert_eq!(templates.join("\n"), expected, "{input}");
    }
}

#[test]
fn jev_pipeline_formatting_preserves_review_limits_and_step_boundaries() {
    let p = Policy {
        access: Access::AskBeforeChanges,
        ..Default::default()
    };
    let pipeline = "ps -C private -o pid,comm | head --lines 5;";
    let (_, checks) = review(&pipeline.repeat(8), &p).unwrap();
    assert_eq!(checks.len(), 8);
    assert!(review(&format!("{} getconf LONG_BIT", pipeline.repeat(8)), &p).is_none());
    let (_, checks) = review(
        "ps -C private -o pid,comm | head -5 | grep --quiet private; getconf LONG_BIT && vmstat 1 3",
        &p,
    ).unwrap();
    assert_eq!(
        checks,
        [
            "ps -C PROCESS -o pid,comm",
            "grep --quiet PATTERN",
            "getconf LONG_BIT",
            "vmstat 1 3"
        ]
    );
}

#[test]
fn expanded_diagnostics_accept_only_bounded_queries_and_hide_operands() {
    let p = Policy {
        access: Access::AskBeforeChanges,
        ..Default::default()
    };
    for input in [
        "vmstat 1 5; iostat -xz 1 3; mpstat -P ALL 2 4",
        "lsof -i :8123; lsof -nP -iTCP:8123 -sTCP:LISTEN",
        "nginx -v 2>&1; /usr/bin/openssl version",
        "systemctl list-dependencies private.service --no-pager",
        "journalctl -u private --utc -o short-iso-precise -n 50 | grep -qi private",
        "ps aux --sort=-etime | head --lines=5",
        "ps -eo pid,comm --sort=-etime,pid | sort -k2,2nr",
        "grep --ignore-case private /etc/hosts | head -c 50",
        "df -h --total; free --human; ip -j addr show",
    ] {
        let Some((Plan::Shell(script), checks)) = review(input, &p) else {
            panic!("{input}")
        };
        assert!(script.contains(ENV));
        assert!(!checks.is_empty());
        for secret in ["8123", "private", "/etc/hosts"] {
            assert!(!checks.join(" ").contains(secret));
        }
    }
    for input in [
        "vmstat 1",
        "vmstat 0 1",
        "vmstat 1 0",
        "iostat 5 999",
        "mpstat -P ALL -1 2",
        "lsof -i :65536",
        "lsof -i :22 -D /tmp/cache",
        "lsof -i :22 /etc/shadow",
        "nginx -t",
        "nginx -s reload",
        "nginx -v -c /tmp/conf",
        "journalctl --utc --rotate",
        "journalctl --utc --file /tmp/log",
        "systemctl --no-pager restart private",
        "systemctl list-dependencies --root=/tmp",
        "ps aux | sort -k2 -o /tmp/sorted",
        "ps aux | grep -qf private",
        "ps aux | head --bytes=/tmp/data",
        "grep --ignore-case private /etc/shadow",
        "curl -fsS http://localhost/health",
        "/tmp/nginx -v",
        "custom --version",
    ] {
        assert!(review(input, &p).is_none(), "{input}");
    }
}

#[test]
fn reviewed_tool_aliases_keep_target_and_log_grants() {
    let mut p = Policy {
        access: Access::AskBeforeChanges,
        files: Files::Read,
        root: "/srv/app".into(),
        ..Default::default()
    };
    let cases = [
        ("git log -1 --oneline", "git log --oneline -n 1"),
        ("docker container ls -a", "docker ps -a"),
        (
            "docker container logs --tail 5 private",
            "docker logs --tail 5 private",
        ),
        ("kubectl get pods --output=wide", "kubectl get pods -o wide"),
    ];
    for (input, _) in cases {
        assert!(review(input, &p).is_none());
    }
    p.queries.docker = true;
    assert!(review(cases[2].0, &p).is_none());
    p.queries.git = true;
    p.queries.docker_logs = true;
    p.queries.kubernetes = Some(ClusterReads {
        context: "test".into(),
        namespace: "private".into(),
        logs: false,
    });
    for (input, normal) in cases {
        let Some((Plan::Shell(script), checks)) = review(input, &p) else {
            panic!("{input}")
        };
        let Plan::Shell(expected) = plan(normal, &p).unwrap() else {
            panic!()
        };
        assert_eq!(script, expected);
        assert!(!checks.join(" ").contains("private"));
    }
    for input in [
        "git log --ext-diff",
        "git log -0",
        "docker container ls -H other",
        "docker container logs --follow private",
        "kubectl get secrets --output=wide",
    ] {
        assert!(review(input, &p).is_none(), "{input}");
    }
}

#[test]
fn jev_candidates_require_a_complete_safe_plan_within_the_grant() {
    let policy = Policy {
        access: Access::AskBeforeChanges,
        files: Files::Read,
        root: "/srv/app".into(),
        ..Default::default()
    };
    let second_pass = |input: &str, p: &Policy| {
        let refusal = plan(input, p).unwrap_err();
        candidate(input, p, &refusal.risks)
    };
    for input in [
        "date -u '+%Y-%m-%d %H:%M:%S'",
        "if true; then getconf LONG_BIT; else uname --kernel-name; fi",
        "ss -lntp sport = :8080",
        "lsblk -o NAME,SIZE,FSTYPE,MOUNTPOINT",
        "ip route show default; vmstat -s",
        "ps -C private -o pid,comm | grep --ignore-case secret",
        "systemctl list-dependencies private.service",
        "uptime; nproc --all && free -h",
    ] {
        let Some((Plan::Shell(rebuilt), checks)) = second_pass(input, &policy) else {
            panic!("{input}")
        };
        assert!(rebuilt.contains(ENV));
        assert!(!checks.join("").contains("private"));
        assert!(!checks.join("").contains("secret"));
        assert!(!checks.join("").contains("8080"));
    }
    for input in [
        "wc -l /srv/app/private.log",
        "grep -n secret /srv/app/private.log | tail -20",
        "cd /srv/app; head -n 20 private.log | sort | uniq -c",
        "cat /srv/app/private.log | grep -Fi secret | wc -l",
    ] {
        let Some((Plan::Batch(_), checks)) = second_pass(input, &policy) else {
            panic!("{input}")
        };
        assert_eq!(checks.len(), 1);
        assert!(!checks[0].contains('/'));
        assert!(!checks[0].contains("private"));
        assert!(!checks[0].contains("secret"));
        let no_files = Policy {
            access: Access::AskBeforeChanges,
            ..Default::default()
        };
        assert!(second_pass(input, &no_files).is_none());
    }
    for input in [
        "getconf LONG_BIT; if false; then rm file; fi",
        "getconf LONG_BIT || systemctl restart web",
        "sudo getconf LONG_BIT",
        "getconf LONG_BIT; sh -c id",
        "getconf LONG_BIT; echo $(id)",
        "getconf LONG_BIT >/tmp/log",
        "getconf LONG_BIT; docker ps",
        "getconf LONG_BIT; git status",
        "getconf LONG_BIT; kubectl get pods",
        "getconf LONG_BIT; /opt/custom",
        "ss -K sport = :22",
        "lsblk -o NAME --sysroot /tmp",
        "getconf LONG_BIT | sort --output=/tmp/file",
        "grep -f /etc/shadow /srv/app/log",
        "grep secret /srv/app/../etc/shadow",
        "wc -l /srv/app2/private",
        "cat /srv/app/log | head -f",
        "cat /srv/app/log | sort -o /tmp/file",
        "head /srv/app/log | grep secret /etc/shadow",
        "cat /srv/app/log | sh",
        "wc -l /srv/app/log; touch bad",
    ] {
        assert!(second_pass(input, &policy).is_none(), "{input}");
    }
    for access in [
        Access::Disabled,
        Access::Ask,
        Access::ReadOnly,
        Access::SnippetsOnly,
        Access::Full,
    ] {
        assert!(
            second_pass(
                "getconf LONG_BIT",
                &Policy {
                    access,
                    ..Default::default()
                }
            )
            .is_none()
        );
    }
}

#[test]
fn approval_marks_only_rejected_spans_in_original_source_order() {
    use crate::ipc::RiskKind::*;
    for (input, expected) in [
        (
            "echo 'rm old'; uptime; rm old; echo done",
            vec![("rm old", Delete)],
        ),
        (
            "echo '巡检'\nif false; then systemctl restart web; else id; fi",
            vec![("systemctl restart web", Service)],
        ),
        (
            "echo '你好' > out; uptime | tee log; sudo id",
            vec![
                ("> out", Redirect),
                ("tee log", Change),
                ("sudo id", Elevated),
            ],
        ),
        (
            "echo x 2>/dev/null; id; bash check.sh",
            vec![("bash check.sh", Script)],
        ),
        (
            "id; docker ps; pwd; custom --status",
            vec![
                ("docker ps", ToolPermission),
                ("custom --status", Unverified),
            ],
        ),
        (
            "false && chmod 640 file; true || touch marker",
            vec![("chmod 640 file", Permissions), ("touch marker", Change)],
        ),
        (
            "case x in x) uptime;; y) rm old;; *) systemctl stop redis;; esac",
            vec![("rm old", Delete), ("systemctl stop redis", Service)],
        ),
        (
            "for x in a b; do echo $x; rm \"$x\"; done",
            vec![("rm \"$x\"", Delete)],
        ),
        ("id &&", vec![("id &&", Syntax)]),
    ] {
        let risks = plan(input, &Policy::default()).unwrap_err().into_risks();
        let found = risks
            .iter()
            .map(|s| (&input[s.range.clone()], s.kind))
            .collect::<Vec<_>>();
        assert_eq!(found, expected, "{input}");
        assert!(risks.windows(2).all(|w| w[0].range.end <= w[1].range.start));
        assert_eq!(
            risks[0].range.start,
            input.rfind(expected[0].0).unwrap(),
            "{input}"
        );
    }
    let excessive = "id;".repeat(65);
    let risks = plan(&excessive, &Policy::default())
        .unwrap_err()
        .into_risks();
    assert_eq!(risks[0].kind, Limit);
    assert_eq!(risks[0].range, 0..excessive.len());
}

#[test]
fn typed_variables_bounded_loops_and_all_case_arms_are_checked() {
    for input in [
        "SERVICE=web-service; systemctl status \"$SERVICE\" --no-pager; journalctl -u \"$SERVICE\" -n 50",
        "PID=$(systemctl show nginx -p MainPID --value); ps -p \"$PID\" -o pid,comm,etime",
        "P=$(pgrep -x nginx); ps -p $P",
        "for service in nginx redis mysql; do echo \"=== $service ===\"; systemctl is-active \"$service\"; systemctl status \"$service\" --no-pager; done",
        "svc=nginx; case \"$svc\" in nginx|redis) uptime;; *) pwd;; esac",
        "if [[ -f /etc/hosts ]]; then cat /etc/hosts; fi",
        "x=hello; if [[ -n \"$x\" && -d /etc ]]; then pwd; fi",
        "ps aux | awk '{print $1,$2}' | sed -n '1,100p'",
        "awk 'NR<=10' /proc/meminfo",
    ] {
        assert!(compile(input).is_ok(), "{input}");
    }
    for input in [
        "PATH=tmp; uptime",
        "CMD=uptime; $CMD",
        "X=$(echo yo); echo $X",
        "x=nginx; echo $HOME",
        "P=$(pgrep nginx); systemctl status \"$P\"",
        "PID=$(pgrep nginx; id); ps -p $PID",
        "P=$(pgrep nginx); ps -p \"x$P\"",
        "P=$(pgrep nginx); echo \"$P\"",
        "for x in a b; do if false; then rm file; fi; done",
        "for x in *; do echo \"$x\"; done",
        "while true; do id; done",
        "case x in x) uptime;; *) systemctl stop nginx;; esac",
        "[[ -f /etc/shadow ]]",
        "if false; then VAR=nginx; fi; echo $VAR",
        "ps aux | awk '{print $1 > \"out\"}'",
        "id | awk '{system(\"id\")}'",
        "id | sed -n '1p;w /tmp/out'",
        "sed -i '1p' /etc/hosts",
        "for a in a b c d e f; do for b in 1 2 3 4 5 6; do echo $b; done; done",
    ] {
        assert!(compile(input).is_err(), "{input}");
    }
}

#[test]
fn optional_tools_pin_targets_and_separate_log_grants() {
    let mut policy = Policy {
        access: Access::ReadOnly,
        files: Files::Read,
        root: "/app".into(),
        ..Default::default()
    };
    let allowed = [
        "docker ps -a; docker images; docker stats --no-stream",
        "docker info; docker version",
        "docker inspect --format '{{.State.Status}}' web",
        "git status; git log -n 10; git branch --show-current; git diff --stat; git rev-parse HEAD",
        "git -C /app status --short",
        "kubectl get pods; kubectl get services -n ops; kubectl get deployments",
    ];
    for input in allowed {
        assert!(plan(input, &policy).is_err(), "{input}");
    }
    policy.queries.docker = true;
    policy.queries.git = true;
    policy.queries.kubernetes = Some(ClusterReads {
        context: "staging".into(),
        namespace: "ops".into(),
        logs: false,
    });
    for input in allowed {
        assert!(
            matches!(plan(input, &policy), Ok(Plan::Shell(_))),
            "{input}"
        );
    }
    let container = "docker logs --tail 100 nginx";
    let pod = "kubectl logs --tail=100 web-0";
    assert!(plan(container, &policy).is_err() && plan(pod, &policy).is_err());
    policy.queries.docker_logs = true;
    policy.queries.kubernetes.as_mut().unwrap().logs = true;
    assert!(plan(container, &policy).is_ok());
    let Plan::Shell(script) = plan(pod, &policy).unwrap() else {
        panic!()
    };
    assert!(script.contains("'--context' 'staging' '--namespace' 'ops'"));
    for input in [
        "docker exec nginx id",
        "docker logs --follow nginx",
        "docker -H other ps",
        "docker inspect nginx",
        "docker inspect --format '{{.Config.Env}}' nginx",
        "docker compose up",
        "docker restart nginx",
        "git pull",
        "git -C /other status",
        "git log --ext-diff",
        "git -c foo=bar status",
        "kubectl get secrets",
        "kubectl --context prod get pods",
        "kubectl get pods --all-namespaces",
        "kubectl get pods -n other",
        "kubectl logs --tail=1 --follow",
        "kubectl get pods -o yaml",
        "kubectl exec web -- id",
        "kubectl delete deployment web",
    ] {
        assert!(plan(input, &policy).is_err(), "{input}");
    }
}

#[test]
fn directory_batches_cannot_escape_or_fall_through_to_a_shell() {
    let policy = Policy {
        access: Access::ReadOnly,
        files: Files::Read,
        root: "/data/app".into(),
        ..Default::default()
    };
    for input in [
        "cd /data/app; pwd; ls -lah; stat web-service; sha256sum web-service",
        "cd /data/app && ls -la && md5sum file",
        "find . -type f -name '*.log'",
        "find /data/app -maxdepth 2 -type d",
        "if test -f /data/app/settings; then cat /data/app/settings; else echo missing; fi",
        "sed -n '1,10p' /data/app/log; awk '{print $1}' /data/app/log",
    ] {
        assert!(compile(input).is_err(), "{input}");
        assert!(
            matches!(plan(input, &policy), Ok(Plan::Batch(_))),
            "{input}"
        );
    }
    for input in [
        "cd /data/app; cat ../secret",
        "cd /data/app2; ls",
        "cat /data/app/../app/file",
        "cd /data/app && cat /etc/shadow",
        "find . -delete",
        "find . -exec id",
        "cd /data/app; cat file; touch other",
        "cd /data/app; cat file > copy",
        "cd /data/app; cat file | sh",
        "find . -maxdepth 99",
        "cd /data/app; stat -L file",
        "if test -e /data/app/log; then cat /data/app/log; else cat /private; fi",
    ] {
        assert!(plan(input, &policy).is_err(), "{input}");
    }
}

#[test]
fn common_diagnostics_are_rebuilt() {
    for command in [
        "uptime",
        "hostname -I",
        "date +%F",
        "id -un",
        "whoami",
        "groups",
        "pwd",
        "who -b",
        "w",
        "uname -a",
        "lscpu",
        "nproc",
        "free -h",
        "vmstat",
        "lsblk -f",
        "df -h /",
        "du -sh /var/log",
        "ls -lah",
        "stat /etc/hosts",
        "cat /etc/os-release",
        "head -n 5 /proc/meminfo",
        "grep -i model /proc/cpuinfo",
        "ps aux --sort=-%mem | head -10",
        "ps -eo pid,user,%cpu,cmd",
        "top -bn1",
        "ps -ef | grep -i nginx | wc -l",
        "pgrep nginx",
        "ss -tulnp",
        "netstat -an",
        "ip -br addr",
        "ip route show",
        "ip link show dev eth0",
        "ifconfig -a",
        "systemctl --no-pager status nginx.service",
        "systemctl is-active sshd",
        "systemctl list-units --type=service --state=running",
        "systemctl --failed",
        "journalctl -u nginx -n 50 --no-pager | grep error",
        "journalctl -b -p err",
        "dmesg | tail -n 20",
        "swapon --show",
        "timedatectl status",
    ] {
        assert!(compile(command).is_ok(), "{command}");
    }
    assert_eq!(
        compile(" /usr/bin/uptime\t|  head -n 1 ").unwrap(),
        format!("{ENV} uptime | {ENV} head '-n' '1'")
    );
}

#[test]
fn batches_preserve_the_structure_and_only_emit_checked_arguments() {
    for input in [
        "uname -m; pwd; id -un",
        "uptime && free -h && df -h",
        "uname\nid",
        "uptime || pwd",
        "uname && whoami",
        "uptime 2>&1",
        "set -e; # service status\nsystemctl status nginx --no-pager\njournalctl -u nginx -n 50 --no-pager",
        "set -eu; (uptime; free -h) && (pwd | wc -l)",
        "systemctl is-active nginx >/dev/null 2>&1 || true",
        "ps aux | grep -E 'nginx|java' | grep -v grep",
        "uname -m; pwd; id -un; systemctl list-units --type=service --all --no-pager | grep -Ei 'web-service|nginx'",
        "if test -e /etc/hosts; then cat /etc/hosts; elif [ -f /etc/issue ]; then uname; else id; fi",
        "if [ -d /var/log ]; then\n ls -lh /var/log\nfi",
        "if true\nthen\nps aux\nelse\npwd\nfi",
        "id &&\n uptime || true",
        "echo '=== 进程 ==='; ps aux 2>/dev/null | head -20",
        "id | grep foo 2> /dev/null",
        "printf '%s\\n' 'a | b' 'x && y' | sort -u | uniq -c",
        "journalctl -u nginx --since \"10 minutes ago\" --no-pager | grep -i 'not found'",
        "journalctl --since='10 minutes ago' --until now -o short-iso",
        "systemctl show web-service -p ActiveState -p SubState -p MainPID -p FragmentPath",
        "systemctl show web-service -p StandardOutput -p StandardError -p NRestarts -p TimeoutStopUSec",
        "systemctl --property=ActiveState,MainPID show nginx.service --value",
        "systemctl show -pActiveState nginx --value",
        "test -r /etc/os-release && sha256sum /etc/os-release",
        "cat /etc/hosts | cut -d ' ' -f1-2 | sort | uniq | wc -l",
        "cat /etc/hostname | tr '[:lower:]' '[:upper:]'",
        "cut -d: -f1 /proc/cpuinfo | sort -u",
        "file -b /etc/hosts; readlink -f /etc/os-release; stat -c '%n %s' /etc/hosts",
        "pstree -ap; pgrep -af nginx; md5sum /etc/hosts",
        "echo '--- service ---'; systemctl is-active --quiet nginx || true",
        "systemctl list-units --type service --state running | grep -i -m 5 nginx",
        "journalctl -u nginx -n 100 | grep -A3 -B 1 -E 'warning|error'",
        "ps -p 123 -o pid,comm,etime,args; ps -e -o pid=,user,comm",
        "printf \"%s\\n\" \"hello world\"",
    ] {
        assert!(compile(input).is_ok(), "{input}");
    }
    assert_eq!(
        compile(" # hello\nuname -m; pwd\nid -un && echo ok || false").unwrap(),
        format!("{ENV} uname '-m'; {ENV} pwd; {ENV} id '-un' && {ENV} echo 'ok' || {ENV} false")
    );
    assert_eq!(
        compile("echo \"it's fine; echo data\" | grep -Ei 'fine|data'").unwrap(),
        format!("{ENV} echo 'it'\\''s fine; echo data' | {ENV} grep '-Ei' 'fine|data'")
    );
}

#[test]
fn every_branch_requires_a_positive_decision() {
    for input in [
        "id; systemctl restart nginx; pwd",
        "true || touch file",
        "set -e; (pwd; rm file) && uptime",
        "if false; then systemctl stop nginx; else id; fi",
        "if id; then uname; elif false; then reboot; fi",
        "if true; then id; else echo x > /tmp/log; fi",
        "id | sort -o /tmp/output",
        "unknown-command; id; journalctl --rotate",
        "id && (uname; id | tee /tmp/x)",
    ] {
        assert_eq!(compile(input), Err(Review::Write), "{input}");
    }
    for input in [
        "# nothing",
        "uname &&",
        "uptime & id",
        "true || custom-tool",
        "id |& grep x",
        "set -x; uname",
        "if true; then id; else custom-tool; fi",
        "if false; then cat /etc/shadow; fi",
        "if true; then id",
        "if true; then fi",
        "if true; then id; else fi",
        "id; (uname; pwd",
        "for x in $(id); do id; done",
        "pwd; cd /var; ls",
        "echo $(id)",
        "echo \"$(id)\"",
        "echo $HOME",
        "echo 'bad",
        "echo \x60id\x60",
        "echo x > /dev/null/other",
        "echo x 2>&3",
        "id < /etc/shadow",
        "id | grep --file=/tmp/pattern",
        "id | grep -m --file=/etc/hosts foo",
        "id | grep -C1 -f file",
        "id | grep -E x /etc/shadow",
        "ls | cut -f1 /etc/shadow",
        "id | sort /tmp/input",
        "ps | uniq in out",
        "cat /proc/1/environ",
        "test -f /tmp/custom",
        "test -e /etc/../etc/hosts",
        "[ -f /etc/shadow ]",
        "readlink -f /tmp/custom",
        "md5sum -c /etc/hosts",
        "file -f /etc/hosts",
        "stat -c '%n' /tmp/x",
        "ls ''",
        "df ''",
        "systemctl show nginx -p Environment",
        "systemctl show nginx --property=MainPID,Environment",
        "systemctl show nginx --root=/tmp -p MainPID",
        "journalctl --since now --rotate",
        "printf '%b' hello",
        "printf '%999999999d' 1",
        "printf -v var x",
        "echo ok; bash -c 'uname; pwd'",
        "echo ok; true || sudo id",
    ] {
        assert!(compile(input).is_err(), "{input}");
    }
    assert!(compile(&"id;".repeat(65)).is_err());
    assert!(compile(&format!("{}id{}", "( ".repeat(50), " )".repeat(50))).is_err());
}

#[cfg(unix)]
#[test]
fn rebuilt_batches_run_with_shell_branch_and_exit_semantics() {
    for (input, stdout, code) in [
        (
            "for svc in nginx redis; do echo \"=== $svc ===\"; done | awk '{print $2}' | sed -n '2p'",
            "redis\n",
            0,
        ),
        (
            "svc=redis; case \"$svc\" in mysql) false;; nginx|redis) echo \"$svc\";; *) false;; esac",
            "redis\n",
            0,
        ),
        (
            "x=hello; if [[ -n \"$x\" && \"$x\" == hello ]]; then echo yes; fi",
            "yes\n",
            0,
        ),
        ("false && echo no || echo yes; echo end", "yes\nend\n", 0),
        (
            "echo test | sort | uniq\nprintf last 2>/dev/null",
            "test\nlast",
            0,
        ),
        (
            "echo test | sort | uniq && false || printf ok",
            "test\nok",
            0,
        ),
        (
            "echo 'A\nB' | sort | uniq\nprintf end 2>/dev/null",
            "A\nB\nend",
            0,
        ),
        ("printf ok |\n grep ok &&\n printf done", "ok\ndone", 0),
        ("set -e; echo first; false; echo skipped", "first\n", 1),
        (
            "if false; then echo no; elif true; then echo yes; else echo no; fi",
            "yes\n",
            0,
        ),
        ("(echo x; echo y) | grep -E 'x|z' && false", "x\n", 1),
        ("printf '%s\\n' 'b' 'a' 'a' | sort | uniq", "a\nb\n", 0),
        (
            "echo \"it's data; false\"; echo hidden >/dev/null 2>&1",
            "it's data; false\n",
            0,
        ),
        (
            "echo '$(id)'; echo 'quoted # value' # ignore\ntrue",
            "$(id)\nquoted # value\n",
            0,
        ),
    ] {
        let script = compile(input).unwrap();
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", &script])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{script}: {output:?}");
        assert_eq!(output.stdout, stdout.as_bytes(), "{script}");
        assert!(output.stderr.is_empty(), "{script}");
    }
}

#[cfg(unix)]
#[test]
fn pid_consumers_require_a_single_positive_number_from_a_successful_query() {
    let script = compile("P=$(pgrep nginx); ps -p \"$P\"").unwrap();
    for (producer, expected) in [
        ("printf 42", 0),
        ("printf 42; false", 125),
        ("printf 0", 125),
        ("printf '1\\n2'", 125),
        ("printf '1;bad'", 125),
        ("printf 2147483648", 125),
        ("true", 125),
    ] {
        let script = script
            .replace(&format!("{ENV} pgrep 'nginx'"), producer)
            .replace(&format!("{ENV} ps '-p'"), "printf '%s'");
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", &script])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(expected), "{script}");
        assert_eq!(
            output.stdout,
            if expected == 0 { "42" } else { "" }.as_bytes()
        );
    }
}

#[test]
fn unknown_arguments_writes_expansions_and_arbitrary_reads_are_never_queries() {
    for command in [
        "",
        " ",
        "|uptime",
        "uptime|",
        "ps | grep nginx | sh",
        "id; reboot",
        "ps\r\nwho",
        "id > file",
        "ls $(id)",
        "ls $HOME",
        "ls ~",
        "ls *",
        "ls \x60id\x60",
        "ls /tmp/../etc",
        "ls /tmp/x",
        "ls 'file'",
        "ls \\x",
        "ls \u{202e}",
        "./uptime",
        "/opt/uptime",
        "/bin/../uptime",
        "PATH=/tmp id",
        "sudo id",
        "env id",
        "bash -c uptime",
        "find /tmp -delete",
        "sed -i s/a/b/ file",
        "date -s 2026",
        "date 122501012026",
        "hostname newname",
        "ss -K",
        "ss -D /tmp/file",
        "ip link set eth0 down",
        "dmesg -c",
        "swapon -a",
        "ps aux | grep -f /etc/passwd",
        "ls | grep a /etc/shadow",
        "id | tail -f",
        "cat /etc/shadow",
        "cat /proc/self/environ",
        "head /dev/random",
        "cat /etc/hosts /etc/passwd",
        "systemctl restart nginx",
        "systemctl edit nginx",
        "systemctl status nginx --root=/tmp",
        "journalctl --rotate",
        "journalctl -u --flush",
        "journalctl --vacuum-size=1M",
        "journalctl -n 10001",
        "ls | head | head | head | head | head",
    ] {
        assert!(compile(command).is_err(), "{command}");
    }
}
