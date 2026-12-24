#!/bin/sh
# Essais de compatibilité côté Linux (lot 1.8, docs/17), dans l'image plisur-clients qui partage le réseau du serveur
# de serveur_compat.sh. Chaque client dépose un fichier différent pour cabinet en mode A (/envoyer/cabinet/) avec ses
# réglages par défaut. Une ligne par client : « COMPAT client|version|OK ou ECHEC|détail ». Les empreintes des
# fichiers envoyés vont dans /r/attendus : le serveur déchiffre ensuite chaque dépôt et compare.
set -u
C=/tmp/c
install -d -m 0700 "$C"
install -m 0600 /k/dupont "$C/dupont"
printf '127.0.0.1 %s\n' "$(cat /k/cle_hote.pub)" > "$C/known_hosts"
: > /r/attendus_linux
H=127.0.0.1
res() { echo "COMPAT $1|$2|$3|$4"; }
nouveau() { head -c "$2" /dev/urandom > "$C/$1"; echo "$1 $(sha256sum "$C/$1" | cut -d' ' -f1)" >> /r/attendus_linux; }
derniere() { grep -v '^\s*$' "$1" | tail -n 1 | tr -d '\r' | cut -c1-140; }

# 1. OpenSSH sftp (référence).
v=$(ssh -V 2>&1 | cut -d, -f1)
nouveau openssh.bin 3000000
printf 'put %s/openssh.bin /envoyer/cabinet/openssh.bin\nbye\n' "$C" > "$C/lot"
if sftp -v -b "$C/lot" -i "$C/dupont" -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile="$C/known_hosts" \
        -o StrictHostKeyChecking=yes dupont@$H > "$C/openssh.out" 2>&1; then
    res "OpenSSH sftp" "$v" OK "$(grep -m1 -o 'kex: algorithm: [^ ]*' "$C/openssh.out")"
else res "OpenSSH sftp" "$v" ECHEC "$(derniere "$C/openssh.out")"; fi

# 2. lftp : passe par le programme ssh du système.
v=$(lftp --version | head -n 1 | sed -n 's/.*Version \([0-9.]*\).*/lftp \1/p')
nouveau lftp.bin 3000000
ssh_lftp="ssh -a -x -i $C/dupont -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=$C/known_hosts -o StrictHostKeyChecking=yes"
if lftp -c "set sftp:connect-program '$ssh_lftp'; set net:max-retries 1; set net:timeout 20; open -u dupont, sftp://$H; put $C/lftp.bin -o /envoyer/cabinet/lftp.bin" > "$C/lftp.out" 2>&1; then
    res "lftp" "$v" OK "via ssh d'OpenSSH"
else res "lftp" "$v" ECHEC "$(derniere "$C/lftp.out")"; fi

# 3. curl : sa propre bibliothèque SSH.
v=$(curl -V | head -n 1 | grep -o 'curl [^ ]*\|libssh[^ ]*' | tr '\n' ' ')
nouveau curl.bin 1000000
e=$(sed 's/^SHA256://' /k/empreinte_hote)
if curl -sS --connect-timeout 20 -u dupont: --key "$C/dupont" --hostpubsha256 "$e" -T "$C/curl.bin" \
        "sftp://$H/envoyer/cabinet/curl.bin" > "$C/curl.out" 2>&1; then
    res "curl" "$v" OK "-"
else res "curl" "$v" ECHEC "$(derniere "$C/curl.out")"; fi

# 4. paramiko (Python), la bibliothèque la plus répandue dans les scripts.
v="paramiko $(python3 -c 'import paramiko; print(paramiko.__version__)')"
nouveau paramiko.bin 1000000
if python3 - > "$C/paramiko.out" 2>&1 <<EOP
import paramiko
c = paramiko.SSHClient()
c.load_host_keys("$C/known_hosts")
c.set_missing_host_key_policy(paramiko.RejectPolicy())
c.connect("$H", username="dupont", key_filename="$C/dupont", look_for_keys=False, allow_agent=False, timeout=20)
s = c.open_sftp()
s.put("$C/paramiko.bin", "/envoyer/cabinet/paramiko.bin", confirm=False)
c.close()
EOP
then res "paramiko" "$v" OK "put(confirm=False)"
else res "paramiko" "$v" ECHEC "$(derniere "$C/paramiko.out")"; fi

# 5. asyncssh (Python).
v="asyncssh $(python3 -c 'import asyncssh; print(asyncssh.__version__)')"
nouveau asyncssh.bin 3000000
if python3 - > "$C/asyncssh.out" 2>&1 <<EOP
import asyncio, asyncssh
async def principal():
    async with asyncssh.connect("$H", username="dupont", client_keys=["$C/dupont"], known_hosts="$C/known_hosts",
                                connect_timeout=20) as conn:
        print("kex:", conn.get_extra_info("kex"))
        async with conn.start_sftp_client() as sftp:
            await sftp.put("$C/asyncssh.bin", "/envoyer/cabinet/asyncssh.bin")
asyncio.run(principal())
EOP
then res "asyncssh" "$v" OK "$(grep -m1 '^kex:' "$C/asyncssh.out")"
else res "asyncssh" "$v" ECHEC "$(derniere "$C/asyncssh.out")"; fi

# 6. rclone (Go).
v=$(rclone version 2>/dev/null | head -n 1)
nouveau rclone.bin 1000000
if rclone copyto "$C/rclone.bin" :sftp:/envoyer/cabinet/rclone.bin --sftp-host "$H" --sftp-user dupont \
        --sftp-key-file "$C/dupont" --sftp-known-hosts-file "$C/known_hosts" --contimeout 20s --retries 1 \
        --low-level-retries 1 > "$C/rclone.out" 2>&1; then
    res "rclone" "$v" OK "-"
else res "rclone" "$v" ECHEC "$(derniere "$C/rclone.out")"; fi

# 7. rclone récent (binaire officiel, si banc/outils/rclone/rclone est présent : monté en /o, hors dépôt).
if [ -x /o/rclone/rclone ]; then
    v=$(/o/rclone/rclone version 2>/dev/null | head -n 1)
    nouveau rclone_recent.bin 3000000
    if /o/rclone/rclone copyto "$C/rclone_recent.bin" :sftp:/envoyer/cabinet/rclone_recent.bin --sftp-host "$H" \
            --sftp-user dupont --sftp-key-file "$C/dupont" --sftp-known-hosts-file "$C/known_hosts" --contimeout 20s \
            --retries 1 --low-level-retries 1 -v > "$C/rclone_recent.out" 2>&1; then
        res "rclone (récent)" "$v" OK "$(grep -m1 -io 'hash[^,]*\|Copied[^ ]*' "$C/rclone_recent.out")"
    else res "rclone (récent)" "$v" ECHEC "$(derniere "$C/rclone_recent.out")"; fi
fi
