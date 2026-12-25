# Paquet RPM de Plisur (doc 19 § 6), pour les systèmes de la famille Fedora qui ont OpenSSH 10 (Fedora 43 mesuré le
# 22/12/2026). Mêmes fichiers et mêmes règles que le paquet Debian (paquet/debian/) : rien n'est effacé au retrait.
# Construit par paquet/construire_rpm.sh à partir des programmes déjà compilés ; essayé par cargo xtask paquets.
# Programmes déjà compilés et dépouillés : pas de paquet de débogage, pas de liens build-id partagés.
%global debug_package %{nil}
%global _build_id_links none
# Les binaires sont paquetés tels que construits, sans être dépouillés ici : ce sont les mêmes octets que ceux d'une
# construction reproductible (EXG-21), et ceux du manifeste des empreintes (EXG-26).
%global __strip /bin/true

Name:           plisur
Version:        %{version_plisur}
Release:        1%{?dist}
Summary:        Serveur SFTP qui ne garde aucun fichier en clair
License:        AGPL-3.0-or-later
BuildArch:      x86_64
# OpenSSH 10.0 au moins (D1) : depuis la 10.0, l'authentification tourne dans un binaire à part (sshd-auth). L'OpenSSH
# 9.9 d'AlmaLinux et RHEL fait tourner Plisur (essai du 22/12, doc 19 § 1), mais sans cette séparation.
Requires:       openssh-server >= 10.0
Requires(pre):  shadow-utils
Source0:        plisur-admin
Source1:        plisur-sftp
Source2:        plisur-facteur
Source3:        plisur-facteur.service
Source4:        plisur-facteur.timer
Source5:        plisur-verifier.service
Source6:        plisur-verifier.timer
Source7:        LICENSE
Source8:        plisur-sshd-compat.service
Source9:        plisur-conservation.service
Source10:       plisur-conservation.timer
Source11:       plisur-journal-copie.service
Source12:       plisur-journal-copie.timer

%description
Plisur expose OpenSSH seul. Chaque fichier déposé est chiffré dès sa réception pour la clé post-quantique de son
destinataire (format age) ; le serveur ne détient aucune clé capable de le lire. Remise par un facteur au compte
isolé, accusés signés, journal chaîné, autocontrôle horaire.

%prep

%build

%install
install -D -m 0755 %{SOURCE0} %{buildroot}/usr/sbin/plisur-admin
install -D -m 0755 %{SOURCE1} %{buildroot}/usr/libexec/plisur/plisur-sftp
install -D -m 0755 %{SOURCE2} %{buildroot}/usr/libexec/plisur/plisur-facteur
for u in %{SOURCE3} %{SOURCE4} %{SOURCE5} %{SOURCE6} %{SOURCE8} %{SOURCE9} %{SOURCE10} %{SOURCE11} %{SOURCE12}; do
    install -D -m 0644 "$u" %{buildroot}/usr/lib/systemd/system/$(basename "$u")
done
install -D -m 0644 %{SOURCE7} %{buildroot}/usr/share/licenses/plisur/LICENSE
# Empreintes des binaires installés (EXG-26, doc 10 § 4) : plisur-admin verifier les compare à chaque passage.
install -d -m 0755 %{buildroot}/usr/share/plisur
(cd %{buildroot} && sha256sum usr/sbin/plisur-admin usr/libexec/plisur/plisur-sftp usr/libexec/plisur/plisur-facteur \
    | sed 's#  #  /#') > %{buildroot}/usr/share/plisur/empreintes.sha256
chmod 0644 %{buildroot}/usr/share/plisur/empreintes.sha256

%pre
# Refus clair sous les minimums (doc 19 § 7) : noyau 5.13 (Landlock), Landlock actif si le système le dit.
cle() {
    maj=$(echo "$1" | cut -d. -f1 | tr -cd '0-9')
    min=$(echo "$1" | cut -d. -f2 | sed 's/[^0-9].*//')
    echo $((${maj:-0} * 1000 + ${min:-0}))
}
noyau=$(uname -r)
# PLISUR_NOYAU sert aux essais : il ne peut que simuler un noyau plus ancien.
if [ -n "${PLISUR_NOYAU:-}" ] && [ "$(cle "$PLISUR_NOYAU")" -lt "$(cle "$noyau")" ]; then
    noyau=$PLISUR_NOYAU
fi
if [ "$(cle "$noyau")" -lt 5013 ]; then
    echo "Plisur refuse de s'installer : noyau Linux $noyau," >&2
    echo "il faut 5.13 au moins (Landlock enferme chaque session SFTP)." >&2
    exit 1
fi
if [ -r /sys/kernel/security/lsm ] && ! grep -q landlock /sys/kernel/security/lsm; then
    echo "Plisur refuse de s'installer : Landlock n'est pas actif." >&2
    echo "Ajoutez landlock au paramètre lsm= du noyau, redémarrez, réinstallez." >&2
    exit 1
fi
getent group plisur-comptes > /dev/null || groupadd --system plisur-comptes
getent group plisur-facteur > /dev/null || groupadd --system plisur-facteur
getent passwd plisur-facteur > /dev/null || useradd --system --no-create-home --home-dir /nonexistent \
    --shell /usr/sbin/nologin --gid plisur-facteur plisur-facteur
exit 0

%post
install -d -m 0755 -o root -g root /etc/plisur /srv/plisur /srv/plisur/comptes /var/lib/plisur
if [ ! -e /etc/plisur/facteur/cle_accuses ]; then
    /usr/sbin/plisur-admin facteur preparer
fi
# Mise à jour ($1 ≥ 2) : comptes au format de cette version, sans rien effacer (ticket #32).
if [ "$1" -ge 2 ]; then
    /usr/sbin/plisur-admin migrer || echo "plisur-admin migrer n'a pas tout fait : le relancer"
fi
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload
    systemctl enable --now plisur-facteur.timer plisur-conservation.timer plisur-journal-copie.timer > /dev/null 2>&1 || :
fi
# Lignes courtes : dnf coupe la sortie des scripts à la largeur du terminal (80 colonnes sans terminal).
echo "Plisur installé. Étapes suivantes :"
echo "  plisur-admin compte creer …"
echo "  plisur-admin ssh installer (écrit la configuration d'OpenSSH, la fait"
echo "  valider, active l'autocontrôle horaire)."

%triggerin -- openssh-server
    # OpenSSH vient de changer (mise à jour, réinstallation) : si Plisur est branché sur OpenSSH, l'autocontrôle
    # tout de suite (doc 19 § 7) ; il ferme le service si la nouvelle version le rend dangereux.
    if { [ -d /run/systemd/system ] && systemctl is-enabled --quiet plisur-verifier.timer 2> /dev/null; } \
        || grep -qs /usr/libexec/plisur/plisur-sftp /etc/ssh/sshd_config; then
        echo "Plisur : OpenSSH a changé, autocontrôle relancé (plisur-admin verifier)."
        if [ -d /run/systemd/system ]; then
            systemctl start --no-block plisur-verifier.service || :
        else
            /usr/sbin/plisur-admin verifier > /dev/null 2>&1 || :
        fi
    fi
exit 0

%preun
if [ "$1" -eq 0 ] && [ -d /run/systemd/system ]; then
    systemctl disable --now plisur-facteur.timer plisur-verifier.timer plisur-conservation.timer \
        plisur-journal-copie.timer plisur-sshd-compat.service > /dev/null 2>&1 || :
fi

%postun
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload > /dev/null 2>&1 || :
fi
if [ "$1" -eq 0 ]; then
    echo "Plisur retiré. Gardés : /etc/plisur, /srv/plisur, /var/lib/plisur,"
    echo "l'utilisateur plisur-facteur et les comptes. La configuration d'OpenSSH"
    echo "écrite par plisur-admin est restée en place : à remplacer par la vôtre."
fi

%files
/usr/sbin/plisur-admin
%dir /usr/libexec/plisur
/usr/libexec/plisur/plisur-sftp
/usr/libexec/plisur/plisur-facteur
%dir /usr/share/plisur
/usr/share/plisur/empreintes.sha256
/usr/lib/systemd/system/plisur-facteur.service
/usr/lib/systemd/system/plisur-facteur.timer
/usr/lib/systemd/system/plisur-verifier.service
/usr/lib/systemd/system/plisur-verifier.timer
/usr/lib/systemd/system/plisur-sshd-compat.service
/usr/lib/systemd/system/plisur-conservation.service
/usr/lib/systemd/system/plisur-conservation.timer
/usr/lib/systemd/system/plisur-journal-copie.service
/usr/lib/systemd/system/plisur-journal-copie.timer
%license /usr/share/licenses/plisur/LICENSE

%changelog
* Fri Dec 25 2026 Guillaume Piron (Untelec) <untelec.pro@gmail.com> - 0.9.1-1
- Mon coffre sans serveur, mise en route refaite : voir CHANGELOG.md.

* Fri Dec 25 2026 Guillaume Piron (Untelec) <untelec.pro@gmail.com> - 0.9.0-1
- Première version à essayer, avant tout audit : voir CHANGELOG.md.

* Thu Dec 24 2026 Guillaume Piron (Untelec) <untelec.pro@gmail.com> - 0.9.0~rc1-1
- Version candidate, à essayer : voir CHANGELOG.md.

* Tue Dec 22 2026 Guillaume Piron (Untelec) <untelec.pro@gmail.com> - 0.1.0-1
- Premier paquet RPM : mêmes fichiers et mêmes règles que le paquet Debian.
