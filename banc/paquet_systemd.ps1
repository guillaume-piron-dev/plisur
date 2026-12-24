# Essai du paquet Plisur avec systemd au travail : un conteneur Debian 13 dont systemd est le premier processus.
# Il faut la capacité SYS_ADMIN (montages des services durcis), sans le mode « privileged » ; réglages éprouvés le 22/12.
# Dans ce conteneur, systemd ne peut ni créer l'espace réseau privé ni monter les identifiants (constat C9, doc 11). Le conteneur est retiré à
# la fin. Prérequis : banc\resultats\paquet\plisur_*.deb (paquet\construire.sh) et age_essai dans banc\resultats\facteur.
$ErrorActionPreference = 'Continue'
$Banc = $PSScriptRoot
$Nom = 'plisur_systemd'
$Image = 'debian@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c'
& docker.exe rm -f $Nom 2>$null | Out-Null
& docker.exe run -d -t --name $Nom -e container=docker --cgroupns=host -v /sys/fs/cgroup:/sys/fs/cgroup:rw `
    --tmpfs /run --tmpfs /run/lock --cap-add SYS_ADMIN --security-opt seccomp=unconfined --security-opt apparmor=unconfined `
    -v "${Banc}\resultats\paquet:/p:ro" -v "${Banc}\resultats\facteur:/b:ro" -v "${Banc}\essais:/e:ro" $Image `
    sh -c 'export DEBIAN_FRONTEND=noninteractive; apt-get update -qq >/dev/null 2>&1 && apt-get install -y -qq systemd systemd-sysv dbus openssh-server >/dev/null 2>&1 && exec /lib/systemd/systemd' | Out-Null
try {
    $t = 0
    do {
        Start-Sleep -Seconds 3; $t += 3
        $etat = (& docker.exe exec $Nom systemctl is-system-running 2>$null) -join ''
    } while ($etat -notmatch '^(running|degraded)$' -and $t -lt 300)
    "systemd : $etat ($t s)"
    & docker.exe exec $Nom sh /e/essai_paquet_systemd.sh 2>&1 | ForEach-Object { "$_" }
} finally {
    & docker.exe rm -f $Nom 2>$null | Out-Null
}
