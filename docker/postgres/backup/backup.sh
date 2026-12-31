#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C # restore picks the newest backup by comparing file-name strings

# Environment variables expected:
# POSTGRES_HOST (default: postgres)
# POSTGRES_PORT (default: 5432)
# POSTGRES_USER
# PGPASSWORD (for authentication)
# BACKUP_DIR (default: /backup)
# RCLONE_CONFIG, RCLONE_REMOTE, RCLONE_BACKUP_FOLDER, BACKUP_RETENTION_DAYS (for Google Drive sync + rotation)

POSTGRES_HOST=${POSTGRES_HOST:-postgres}
POSTGRES_PORT=${POSTGRES_PORT:-5432}
BACKUP_DIR=${BACKUP_DIR:-/backup}
STAMP=$(date +%F_%H%M%S)

# Backups are backup-YYYY-MM-DD_HHMMSS.sql.gz. Older runs wrote backup-YYYY-MM-DD.sql.gz.
# Partial files live under a dot-name, so they never match this pattern.
BACKUP_NAME_RE='^backup-([0-9]{4}-[0-9]{2}-[0-9]{2})(_([0-9]{6}))?\.sql\.gz$'

# A file being written (dump or download); removed on any exit that did not rename it into place.
TMP_FILE=""
trap '[ -z "$TMP_FILE" ] || rm -f -- "$TMP_FILE"' EXIT

usage() {
  echo "Postgres backup/restore utility (whole cluster: every database)"
  echo "Usage (backup):   docker compose run --rm pg-backup"
  echo "Usage (restore):  docker compose run --rm pg-backup --restore --date=YYYY-MM-DD --yes"
  echo "  --date=YYYY-MM-DD restores the newest backup of that day;"
  echo "  --date=YYYY-MM-DD_HHMMSS restores that exact backup."
  echo "  Local ./backups is searched first, then Google Drive."
  exit 1
}

# Parse args
RESTORE_MODE=false
RESTORE_DATE=""
CONFIRM=false
for arg in "$@"; do
  case $arg in
    --restore) RESTORE_MODE=true ;;
    --date=*) RESTORE_DATE="${arg#*=}" ;;
    --yes) CONFIRM=true ;;
    --help|-h) usage ;;
  esac
done

mkdir -p "$BACKUP_DIR"

# Backup names in $BACKUP_DIR, one per line. nullglob: no match means no output, not an error.
local_names() {
  shopt -s nullglob
  local f
  for f in "$BACKUP_DIR"/backup-*.sql.gz; do basename "$f"; done
}

# Reads backup names on stdin; prints the newest one matching $RESTORE_DATE, or nothing.
pick_backup() {
  local name date key best="" best_key=""
  while IFS= read -r name; do
    if [[ $name =~ $BACKUP_NAME_RE ]]; then
      date=${BASH_REMATCH[1]}
      key="${date}_${BASH_REMATCH[3]:-000000}"
      if [ "$date" = "$RESTORE_DATE" ] || [ "$name" = "backup-$RESTORE_DATE.sql.gz" ]; then
        if [ -z "$best_key" ] || [[ $key > $best_key ]]; then
          best=$name
          best_key=$key
        fi
      fi
    fi
  done
  printf '%s\n' "$best"
}

if [ "$RESTORE_MODE" = true ]; then
  if [ -z "$RESTORE_DATE" ]; then
    echo "ERROR: --restore requires --date=YYYY-MM-DD or --date=YYYY-MM-DD_HHMMSS" >&2
    exit 2
  fi
  if ! [[ $RESTORE_DATE =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}(_[0-9]{6})?$ ]]; then
    echo "ERROR: --date must be YYYY-MM-DD or YYYY-MM-DD_HHMMSS, got: $RESTORE_DATE" >&2
    exit 2
  fi

  NAME=$(local_names | pick_backup)
  if [ -z "$NAME" ]; then
    echo "Local backup not found, checking ${RCLONE_REMOTE}:${RCLONE_BACKUP_FOLDER} ..."
    NAME=$(rclone lsf "${RCLONE_REMOTE}:${RCLONE_BACKUP_FOLDER}" | pick_backup)
    if [ -z "$NAME" ]; then
      echo "ERROR: no backup for $RESTORE_DATE found locally or on Drive" >&2
      echo "Run: rclone lsf ${RCLONE_REMOTE}:${RCLONE_BACKUP_FOLDER}   to see what's available" >&2
      exit 3
    fi
    TMP_FILE=$(mktemp "$BACKUP_DIR/.download-XXXXXX")
    rclone copyto "${RCLONE_REMOTE}:${RCLONE_BACKUP_FOLDER}/${NAME}" "$TMP_FILE"
    mv -f "$TMP_FILE" "$BACKUP_DIR/$NAME"
    TMP_FILE=""
  fi
  FILE="$BACKUP_DIR/$NAME"
  echo "Selected backup: $NAME"

  if [ "$CONFIRM" != true ]; then
    echo "This will REPLACE every database in the backup with the contents of:"
    echo "  $FILE"
    echo "Re-run with --yes to confirm."
    exit 1
  fi

  echo "Restoring full cluster from $NAME ..."
  # NOTE: cannot use -v ON_ERROR_STOP=1 here. pg_dumpall --clean always emits statements
  # dropping/recreating the bootstrap role we're connected through to replay the script, and
  # Postgres always refuses those ("current user cannot be dropped", "role ... already exists")
  # -- expected and harmless, but with ON_ERROR_STOP either one would abort the ENTIRE restore
  # right there, potentially after real databases have already been dropped but before they're
  # recreated. Instead: let the whole script run, then fail loudly on any OTHER error that isn't
  # one of these two known-benign cases (verified against a real restore into an isolated
  # instance -- both the schema and data come back correctly despite these two lines).
  RESTORE_LOG=$(mktemp)
  gunzip -c "$FILE" | psql "host=$POSTGRES_HOST port=$POSTGRES_PORT dbname=postgres user=$POSTGRES_USER" 2>&1 | tee "$RESTORE_LOG"
  UNEXPECTED_ERRORS=$(grep '^ERROR:' "$RESTORE_LOG" | grep -v -e 'current user cannot be dropped' -e 'role ".*" already exists' || true)
  rm -f "$RESTORE_LOG"
  if [ -n "$UNEXPECTED_ERRORS" ]; then
    echo "Restore encountered unexpected errors:" >&2
    echo "$UNEXPECTED_ERRORS" >&2
    exit 4
  fi
  echo "Restore complete."
else
  FILENAME="backup-$STAMP.sql.gz"
  FILE="$BACKUP_DIR/$FILENAME"
  echo "Creating full cluster backup: $FILE"
  # Written under a dot-name and renamed only when pg_dumpall succeeded (pipefail).
  TMP_FILE=$(mktemp "$BACKUP_DIR/.partial-XXXXXX")
  pg_dumpall -h "$POSTGRES_HOST" -p "$POSTGRES_PORT" -U "$POSTGRES_USER" --clean --if-exists | gzip > "$TMP_FILE"
  mv -f "$TMP_FILE" "$FILE"
  TMP_FILE=""
  echo "Backup complete."

  echo "Uploading to ${RCLONE_REMOTE}:${RCLONE_BACKUP_FOLDER}/${FILENAME} ..."
  rclone copyto "$FILE" "${RCLONE_REMOTE}:${RCLONE_BACKUP_FOLDER}/${FILENAME}"

  echo "Rotating backups older than ${BACKUP_RETENTION_DAYS:-7} days ..."
  rclone delete "${RCLONE_REMOTE}:${RCLONE_BACKUP_FOLDER}" --min-age "${BACKUP_RETENTION_DAYS:-7}d"

  echo "Done: $FILENAME"
fi
