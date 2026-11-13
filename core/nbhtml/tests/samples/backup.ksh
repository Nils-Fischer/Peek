#!/bin/ksh
# Rotate nightly backups; keep the last $KEEP archives.
typeset -i KEEP=${KEEP:-7}
typeset SRC=/srv/data DEST=/backup
typeset stamp=$(date +%Y%m%d)

function log {
    print -u2 -- "[$(date +%H:%M:%S)] $*"
}

[[ -d $DEST ]] || mkdir -p "$DEST" || exit 1

log "archiving $SRC"
if ! tar -czf "$DEST/data-$stamp.tar.gz" -C "$SRC" .; then
    log "tar failed"
    exit 2
fi

set -A archives $(ls -1t "$DEST"/data-*.tar.gz)
typeset -i i=0
for f in "${archives[@]}"; do
    (( i++ < KEEP )) && continue
    log "removing $f"
    rm -f -- "$f"
done
log "done: ${#archives[@]} archives, kept $KEEP"

(( total = 10#08 + 1 ))
if [[ $dest == @(s3|gs)://* ]]; then
    cat <<-EOF
	Transferred $total snapshots
	EOF
fi
