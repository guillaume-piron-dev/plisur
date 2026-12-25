<div class="defile" role="group" tabindex="0" aria-label="Logiciels SFTP essayés">
<table>
<caption>Clients SFTP essayés sur un vrai serveur Plisur, réglages par défaut (décembre 2026)</caption>
<thead><tr><th scope="col">Client</th><th scope="col">Résultat</th><th scope="col">Ce qu'il faut savoir</th></tr></thead>
<tbody>
<tr><th scope="row">WinSCP (Windows)</th><td class="etat-ok">Compatible</td><td>Version 6.5 ou plus récente, sans aucun réglage. Essayé : 6.7.2.</td></tr>
<tr><th scope="row">OpenSSH, Linux</th><td class="etat-ok">Compatible</td><td>Version 9.0 ou plus récente. Essayés : 9.2 (Debian 12), 9.6 (Ubuntu 24.04), 10.0 (Debian 13).</td></tr>
<tr><th scope="row">OpenSSH, macOS</th><td>Non mesuré</td><td>Ses versions 9.x devraient suffire, mais rien n'est encore essayé.</td></tr>
<tr><th scope="row">OpenSSH de Microsoft (version GitHub)</th><td class="etat-ok">Compatible</td><td>Version 10 ou plus récente. Essayé : 10.4.</td></tr>
<tr><th scope="row">lftp, rclone récent</th><td class="etat-ok">Compatible</td><td>lftp passe par OpenSSH ; rclone en version officielle récente (essayé : 1.76).</td></tr>
<tr><th scope="row">OpenSSH livré avec Windows</th><td class="etat-non">Refusé</td><td>La version 9.5 livrée avec Windows n'a aucun échange post-quantique : installer celle de Microsoft sur GitHub, ou WinSCP.</td></tr>
<tr><th scope="row">curl, paramiko, anciens rclone</th><td class="etat-non">Refusés</td><td>Leurs bibliothèques SSH ne connaissent pas encore l'échange post-quantique : faire passer ces scripts par OpenSSH.</td></tr>
<tr><th scope="row">FileZilla</th><td>Non mesuré</td><td>Pas encore essayé : ne pas compter dessus avant la mesure.</td></tr>
</tbody>
</table>
</div>
