#!/bin/sh
. /etc/os-release; echo "systeme: $PRETTY_NAME"
v=""
if command -v apt-get >/dev/null 2>&1; then apt-get update -qq >/dev/null 2>&1; v=$(apt-cache policy openssh-server | awk '/Candidate/{print $2}')
elif command -v dnf >/dev/null 2>&1; then v=$(dnf -q list --available openssh-server 2>/dev/null | awk 'END{print $2}')
elif command -v zypper >/dev/null 2>&1; then v=$(zypper -q --non-interactive info openssh-server 2>/dev/null | awk '/^Version/{print $3}')
elif command -v apk >/dev/null 2>&1; then apk update -q >/dev/null 2>&1; v=$(apk policy openssh-server 2>/dev/null | sed -n 2p | tr -d ' :')
elif command -v pacman >/dev/null 2>&1; then pacman -Sy >/dev/null 2>&1; v=$(pacman -Si openssh | awk '/^Version/{print $3}'); fi
echo "openssh-server: $v"
if ldd --version >/dev/null 2>&1; then echo "libc: $(ldd --version 2>&1 | head -1)"; else echo "libc: musl"; fi