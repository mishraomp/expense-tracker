FROM postgres:18

RUN apt-get update \
  && apt-get install -y --no-install-recommends rclone ca-certificates \
  && rm -rf /var/lib/apt/lists/*

COPY backup.sh /scripts/backup.sh

RUN chmod +x /scripts/backup.sh

# Job container: no args = backup, `--restore --date=YYYY-MM-DD --yes` = restore.
# Set as ENTRYPOINT (not CMD) so leading-dash restore flags reach backup.sh directly
# instead of being caught by the inherited postgres docker-entrypoint.sh, which treats
# any first arg starting with "-" as a flag for the postgres server itself.
ENTRYPOINT ["/scripts/backup.sh"]
