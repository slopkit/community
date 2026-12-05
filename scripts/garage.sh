#!/usr/bin/env bash
#
# Starts a throwaway single-node Garage (the S3 server Push runs) for the
# S3 integration test, and prints the `export S3_TEST_*=…` lines to eval:
#
#   eval "$(scripts/garage.sh "$dir")"
#
# Needs `garage` on PATH (scripts/ci.sh puts it there). The server runs in
# the background with its data under $1; stop it with `kill $GARAGE_PID`.
set -euo pipefail

dir="${1:?usage: scripts/garage.sh DIR}"
mkdir -p "$dir/meta" "$dir/data"
port() { shuf -i 20000-60000 -n 1; }
s3="$(port)" rpc="$(port)" admin="$(port)"
secret="$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')"
cat >"$dir/garage.toml" <<TOML
metadata_dir = "$dir/meta"
data_dir = "$dir/data"
db_engine = "sqlite"
replication_factor = 1
rpc_bind_addr = "127.0.0.1:$rpc"
rpc_public_addr = "127.0.0.1:$rpc"
rpc_secret = "$secret"

[s3_api]
s3_region = "garage"
api_bind_addr = "127.0.0.1:$s3"
root_domain = ".s3.garage.localhost"

[admin]
api_bind_addr = "127.0.0.1:$admin"
TOML
g() { garage -c "$dir/garage.toml" "$@"; }

g server >"$dir/log" 2>&1 &
pid=$!
for _ in $(seq 1 50); do
  g status >/dev/null 2>&1 && break
  sleep 0.2
done
node="$(g node id -q | cut -d@ -f1)"
g layout assign -z dc1 -c 1G "$node" >/dev/null
g layout apply --version 1 >/dev/null
g bucket create hub-test >/dev/null
key="$(g key create hub-test)"
key_id="$(printf '%s\n' "$key" | grep -o 'GK[0-9a-f]*' | head -1)"
key_secret="$(printf '%s\n' "$key" | grep -i 'secret key' | grep -o '[0-9a-f]\{64\}' | head -1)"
g bucket allow --read --write --owner hub-test --key hub-test >/dev/null

cat <<ENV
export GARAGE_PID=$pid
export S3_TEST_ENDPOINT=http://127.0.0.1:$s3
export S3_TEST_BUCKET=hub-test
export S3_TEST_ACCESS_KEY_ID=$key_id
export S3_TEST_SECRET_ACCESS_KEY=$key_secret
export S3_TEST_REGION=garage
ENV
