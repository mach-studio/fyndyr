#!/usr/bin/env bash
# Start a throwaway OpenSSH server for the SFTP conformance tests
# (tests/sftp_conformance_tests.rs), then run them from another terminal.
#
#   scripts/sftp-test-server.sh [port]       # default port 2222
#
# It runs as you, listens on 127.0.0.1 only, accepts only a key it creates,
# and keeps everything (host key, client key, known_hosts, config, log) in a
# temporary folder that is deleted when you stop it with Ctrl-C.
#
# Linux:  needs the OpenSSH server binary (Debian/Ubuntu: `sudo apt install
#         openssh-server`; Fedora: `sudo dnf install openssh-server`). It is
#         started directly, so the system ssh service can stay disabled.
# macOS:  /usr/sbin/sshd is built in; Remote Login can stay off. If macOS asks
#         whether sshd may accept incoming connections, allow it.
set -euo pipefail

port="${1:-2222}"
sshd="$(command -v sshd || true)"
for candidate in /usr/sbin/sshd /usr/local/sbin/sshd /opt/homebrew/sbin/sshd; do
    [[ -n "$sshd" ]] && break
    [[ -x "$candidate" ]] && sshd="$candidate"
done
if [[ -z "$sshd" ]]; then
    echo "sshd not found: install the OpenSSH server (see the notes at the top)" >&2
    exit 1
fi

dir="$(mktemp -d "${TMPDIR:-/tmp}/fyndyr-sftp.XXXXXX")"
cleanup() {
    [[ -f "$dir/sshd.pid" ]] && kill "$(cat "$dir/sshd.pid")" 2>/dev/null || true
    rm -rf "$dir"
}
trap cleanup EXIT

ssh-keygen -q -t ed25519 -N '' -C fyndyr-test-host -f "$dir/host_key"
ssh-keygen -q -t ed25519 -N '' -C fyndyr-test-client -f "$dir/client_key"
cp "$dir/client_key.pub" "$dir/authorized_keys"
chmod 600 "$dir/authorized_keys"
echo "[127.0.0.1]:$port $(cut -d' ' -f1,2 "$dir/host_key.pub")" > "$dir/known_hosts"

cat > "$dir/sshd_config" <<CONFIG
Port $port
ListenAddress 127.0.0.1
HostKey $dir/host_key
PidFile $dir/sshd.pid
AuthorizedKeysFile $dir/authorized_keys
PubkeyAuthentication yes
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
StrictModes no
AllowUsers $(id -un)
Subsystem sftp internal-sftp
CONFIG

cat <<USAGE
Test SFTP server on 127.0.0.1:$port (Ctrl-C stops it and deletes $dir).
In another terminal, from the repository:

  export FYNDYR_SFTP_TEST=$(id -un)@127.0.0.1:$port
  export FYNDYR_SFTP_KEY=$dir/client_key
  export FYNDYR_SFTP_KNOWN_HOSTS=$dir/known_hosts
  cargo test --test sftp_conformance_tests -- --ignored

USAGE

# sshd needs its own absolute path; -D stays in the foreground, -e logs here

"$sshd" -D -e -f "$dir/sshd_config"
