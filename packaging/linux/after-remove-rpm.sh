#!/bin/sh
# The .rpm does not own the manual's folders, so that they would stay behind, empty.
# Not on an upgrade ($1 is then 1 or more). Only empty folders are removed.
if [ "${1:-0}" = 0 ] && [ -d /usr/share/doc/ownoscope ]; then
    find /usr/share/doc/ownoscope -depth -type d -empty -delete || true
fi
exit 0
