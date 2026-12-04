# Developer commands. See docs/conception/08-exploitation.md, section 10.

set working-directory := 'server'

pg_url := "postgres://postgres:askarr@127.0.0.1:55432/postgres"
mysql_url := "mysql://root:askarr@127.0.0.1:53306/mysql"
mariadb_url := "mysql://root:askarr@127.0.0.1:53307/mysql"

default:
    @just --list

# Development server: fake services, pairing code ASKR-DEV2, data in server/.askarr-dev
dev:
    cargo run -- serve --dev

# Unit and API tests on SQLite
test:
    cargo test --workspace

# Format, lint and the OpenAPI file
check:
    cargo fmt --all --check
    cargo clippy --all-targets --workspace -- -D warnings
    cargo test --test api openapi_file_is_up_to_date

# Writes api/openapi.json from the server's types
openapi:
    cargo run -q -- openapi > ../api/openapi.json

# API tests on PostgreSQL, MySQL and MariaDB, in throwaway containers
test-db:
    #!/usr/bin/env bash
    set -euo pipefail
    trap 'docker rm -f askarr-test-pg askarr-test-mysql askarr-test-maria >/dev/null 2>&1 || true' EXIT
    docker run -d --rm --name askarr-test-pg -e POSTGRES_PASSWORD=askarr -p 55432:5432 postgres:17-alpine >/dev/null
    docker run -d --rm --name askarr-test-mysql -e MYSQL_ROOT_PASSWORD=askarr -p 53306:3306 mysql:8.4 >/dev/null
    docker run -d --rm --name askarr-test-maria -e MARIADB_ROOT_PASSWORD=askarr -p 53307:3306 mariadb:11.4 >/dev/null
    for i in $(seq 1 60); do
      docker logs askarr-test-mysql 2>&1 | grep -q "ready for connections.*port: 3306" \
        && docker logs askarr-test-maria 2>&1 | grep -q "ready for connections" \
        && docker exec askarr-test-pg pg_isready -U postgres >/dev/null 2>&1 && break
      sleep 2
    done
    for url in {{pg_url}} {{mysql_url}} {{mariadb_url}}; do
      echo "== ${url%%:*} (${url##*@})"
      ASKARR_TEST_DATABASE_URL="$url" cargo test --test api --test titles --test agent --test claude --test codex --test fiches --test library --test jellyfin --test reviews
    done

# Dependency audit (licenses, advisories)
deny:
    cargo deny check

# Server image
[working-directory: '.']
image:
    docker build -f docker/Dockerfile -t askarr:dev .
