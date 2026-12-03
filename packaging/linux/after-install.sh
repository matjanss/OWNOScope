#!/bin/sh
# Run by the .deb and .rpm packages after installing: makes the USB rule hold at once,
# also for a scope that is plugged in. Without udev (a container) there is nothing to do.
if command -v udevadm > /dev/null 2>&1; then
    udevadm control --reload-rules > /dev/null 2>&1 || true
    udevadm trigger --subsystem-match=usb --attr-match=idVendor=5345 \
        --attr-match=idProduct=1234 > /dev/null 2>&1 || true
fi
exit 0
