# Development machines and cross-checks

Moved out of CLAUDE.md on 2026-12-20.

## The libusb side on Linux
`cargo build --release --features libusb` uses the system's libusb
(`libusb-1.0-0-dev`); without that package add `,rusb/vendored`, which builds libusb
from the crate's source. CI builds only the default features.

## Package test machines
`~/.cache/ownoscope-vms/` (Ubuntu 26.04 and Fedora 44 images, 2.6 GB): `start.sh <image in
images/> [scope]` boots a fresh one (changes are dropped at the next start), `vmssh` runs
a command in it, `vmssh poweroff` ends it. The login key goes in as a systemd credential
(the seed disk's cloud-init files arrive garbled). One machine at a time. Locally built
packages need this computer's glibc, so they install only on such new systems.

FreeBSD 15.1 machine: `~/.cache/ownoscope-freebsd/` (`start.sh [scope]`, `vmssh`, login
key, `seed/`); its disks were deleted 2026-12-03. To make it again: download
`FreeBSD-15.1-RELEASE-amd64-BASIC-CLOUDINIT-ufs.qcow2.xz`, unpack as `vm.qcow2`, grow it
(`qemu-img resize`), copy `/usr/share/OVMF/OVMF_VARS_4M.fd` to `vars.fd`. Give it 2 GB
and 4 GB of swap in a memory-capped scope (a 4 GB machine ran the computer out of
memory). Build with `-j3`; source to `/root/ownoscope` (`git archive`). Never cut it off
while it first boots (make `vm.qcow2` again if it hangs); if SSH refuses the key after
that, run `seed/user-data` in it from the console (login `root`, no password). USB
devices go in with `device_add usb-host,...` on `monitor.sock`; `vmssh poweroff` ends it.

## Type checks for the other systems
`cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu` (or `aarch64-apple-darwin`)
(also `x86_64-unknown-freebsd`, with `PKG_CONFIG_ALLOW_CROSS=1`) works with a
stand-in C compiler: a script that creates the `-o` file, given in
`CC_<target>`, `CXX_<target>` and `AR_<target>`. Nothing is linked or run.
