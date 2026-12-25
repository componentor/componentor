#!/bin/sh
# Every test of the server, the migrations, the accounts and the control plane, on every database:
#
#   ./test-databases.sh                       SQLite, PostgreSQL, MySQL and MariaDB
#   ./test-databases.sh mysql sqlite          only these
#   ./test-databases.sh mysql -- races        only tests with this in their name
#
# It needs Docker. It starts servers of its own on free ports and removes them at the end. They keep
# their data in memory: tests make and change many tables, and a disk would make them wait for each one.
# The rest of their settings are the usual ones, as in .forgejo/workflows/build.yml.
set -eu
cd "$(dirname "$0")"

databases=
while [ $# -gt 0 ]; do
  case $1 in
    sqlite | postgres | mysql | mariadb) databases="$databases $1" ;;
    --) shift; break ;;
    *) echo "There is no database called $1. Choose from sqlite, postgres, mysql and mariadb." >&2; exit 2 ;;
  esac
  shift
done
databases=${databases:-sqlite postgres mysql mariadb}

name=componentor-test-$$
remove() {
  for database in postgres mysql mariadb; do docker rm -f -v "$name-$database" >/dev/null 2>&1 || true; done
}
trap remove EXIT
trap 'exit 130' INT TERM

start() { # the database, its port, the folder with its data, and the rest of `docker run`
  database=$1 port=$2 data=$3
  shift 3
  docker run -d --name "$name-$database" -p "127.0.0.1::$port" --tmpfs "$data" "$@" >/dev/null
}
for database in $databases; do
  case $database in
    postgres) start postgres 5432 /var/lib/postgresql -e POSTGRES_PASSWORD=password postgres:18-alpine ;;
    mysql) start mysql 3306 /var/lib/mysql -e MYSQL_ROOT_PASSWORD=password mysql:8.4 ;;
    mariadb) start mariadb 3306 /var/lib/mysql -e MARIADB_ROOT_PASSWORD=password mariadb:11.8 ;;
  esac
done

# The same packages in one command each time, or Cargo builds the framework again for each choice.
run() { cargo test -p componentor-server -p componentor-migrations -p componentor-accounts -p componentor-control-plane "$@"; }
export DB_CONNECTION=default
# At most 12 tests at once: each has connections of its own, and PostgreSQL takes 100 in all.
cores=$(getconf _NPROCESSORS_ONLN)
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-$((cores < 12 ? cores : 12))}"
run --no-run

# Over the network, because the servers first start once without it to set themselves up.
answers() {
  case $1 in
    postgres) docker exec "$name-$1" pg_isready -q -h 127.0.0.1 -U postgres ;;
    mysql) docker exec "$name-$1" mysqladmin ping -h 127.0.0.1 -ppassword --silent ;;
    mariadb) docker exec "$name-$1" healthcheck.sh --connect --innodb_initialized ;;
  esac >/dev/null 2>&1
}

failed= times=
for database in $databases; do
  if [ "$database" = sqlite ]; then
    export DATABASE_URL='sqlite://storage/app/testing.sqlite?mode=rwc'
  else
    tries=0
    until answers "$database"; do
      tries=$((tries + 1))
      if [ $tries = 120 ]; then docker logs "$name-$database" >&2; echo "$database didn't start" >&2; exit 1; fi
      sleep 1
    done
    address=$(docker port "$name-$database" | head -n 1 | sed 's/.* //')
    case $database in
      postgres) export DATABASE_URL="postgres://postgres:password@$address/componentor" ;;
      *) export DATABASE_URL="mysql://root:password@$address/componentor" ;;
    esac
  fi
  echo "== $database"
  since=$(date +%s)
  run --no-fail-fast -- "$@" || failed="$failed $database"
  times="$times $database: $(($(date +%s) - since)) s."
  # MySQL counts what the tests asked of it, which says more than the time on a busy machine.
  if [ "$database" = mysql ] && [ $# = 0 ]; then
    run --test budget -- --ignored --nocapture || failed="$failed budget"
  fi
done

echo "Seconds after compiling:$times"
if [ -n "$failed" ]; then echo "Failed:$failed" >&2; exit 1; fi
