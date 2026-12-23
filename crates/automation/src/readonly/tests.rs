use super::*;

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
        "for x in a; do id; done",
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
        ("false && echo no || echo yes; echo end", "yes\nend\n", 0),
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
