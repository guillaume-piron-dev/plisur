# 01 — État de l'art du transfert de fichiers sécurisé (décembre 2026)

## 1. Les protocoles en usage

| Protocole | État en 2026 | Ce qu'on en retient |
|---|---|---|
| FTP | En clair (identifiants compris). À proscrire. | Le mot « FTP » reste dans le langage courant, pas dans le produit. |
| FTPS (FTP + TLS) | Encore utilisé, deux connexions (contrôle et données), compliqué à faire passer dans les pare-feu. | Non retenu en v1. |
| SFTP (sur SSH) | Le standard de fait : un seul port, clients partout (OpenSSH `sftp`, WinSCP, FileZilla, scripts, bibliothèques). | **Base du projet.** |
| HTTPS (portails web, WebDAV, AS2) | Pratique, mais c'est là que se trouvent la plupart des failles MFT récentes (voir doc 02). | Exclu en v1. |
| Outils de partage chiffré de bout en bout (Send et dérivés, Lufi, SkySend…) | Le fichier est chiffré dans le navigateur, le serveur ne voit que du chiffré. | Bonne idée à reprendre, mais sans navigateur ni lien partageable. |

## 2. SSH en 2026 : le post-quantique est devenu la norme

- OpenSSH utilise par défaut l'échange de clés hybride `mlkem768x25519-sha256` (ML-KEM-768 de la NIST + X25519)
  depuis la version 10.0 (avril 2025). Depuis la 10.1, le client **avertit** quand une connexion n'est pas protégée
  contre le « stocker maintenant, déchiffrer plus tard ».
- L'IETF a publié en août 2026 le RFC 10042 (échange hybride ML-KEM pour SSH).
- OpenSSH 10.0 a aussi séparé l'authentification dans un binaire à part (`sshd-auth`) et désactivé les échanges
  Diffie-Hellman à corps fini côté serveur. OpenSSH 9.8 a ajouté `PerSourcePenalties`, activé par défaut, qui bloque
  les adresses qui échouent à s'authentifier ou font planter le serveur.
- L'ANSSI publie des recommandations pour un usage sécurisé d'OpenSSH et un document sur la transition post-quantique
  de SSH.
- Les signatures post-quantiques (ML-DSA) ne sont pas encore dans OpenSSH : les clés d'hôte et d'utilisateur restent
  Ed25519. Ce n'est pas urgent : une signature ne peut pas être « déchiffrée plus tard », il suffit de changer les clés
  avant l'arrivée d'un ordinateur quantique capable.

### Côté clients Windows

| Client | Échange de clés post-quantique |
|---|---|
| OpenSSH pour Windows (`sftp.exe`) | oui pour la version de Microsoft sur GitHub (10.4p1 mesurée le 21/12) ; **non** pour celle livrée avec Windows (9.5p2) — doc 17 |
| PuTTY / PSFTP | ML-KEM depuis 0.83 (février 2025), NTRU Prime depuis 0.78 |
| WinSCP | oui, cœur SSH mis à niveau sur les versions de PuTTY récentes (6.7.2 mesurée le 21/12 : dépôt réussi avec les réglages par défaut, doc 17) |
| FileZilla | **incertain** : un ticket récent du suivi FileZilla montre l'absence de `sntrup761x25519`, un autre demande le statut du post-quantique. Non mesuré au lot 1.8 (le site de FileZilla refuse le téléchargement automatisé) : ne pas promettre la compatibilité (doc 17). |

Conséquence : le serveur exige le post-quantique par défaut, avec une dérogation **par compte** pour un client
ancien, signalée dans les journaux et les accusés de réception (voir doc 04).

## 3. Les bibliothèques SSH en Rust

`russh` est la bibliothèque SSH client et serveur de référence en Rust (0.66 au moment de la recherche) : échange post-quantique,
mitigation Terrapin, règles internes contre les paniques. Mais elle a accumulé en 2026 une série d'avis de sécurité,
surtout des dénis de service **avant authentification** (allocations sans limite, paniques sur entrées malformées). Elle
convient pour le **client** de bureau ; elle ne doit pas porter la partie exposée du **serveur** (doc 04, décision D1).

## 4. Chiffrement de fichiers : age est devenu post-quantique

- Le format **age** (spécification C2SP `age-encryption.org/v1`) est simple, sans options, audité par la communauté.
- age v1.3.0 (décembre 2025) a ajouté les clés hybrides post-quantiques (`age1pq1…`, ML-KEM-768 + X25519 via HPKE) ;
  **age v1.4.0 les génère par défaut** et avertit à chaque usage d'une ancienne clé non post-quantique.
- L'implémentation Rust **rage 0.13** prend en charge ces destinataires `age1pq1…`, génère des clés hybrides par
  défaut et offre `AGE_PQC_REQUIRED=YES` pour refuser tout destinataire classique.
- Le contenu est chiffré par blocs de 64 Kio (ChaCha20-Poly1305) : on peut chiffrer **en flux**, au fil de la
  réception, sans jamais écrire le clair sur le disque.
- Limite à connaître : age chiffre mais **n'authentifie pas l'expéditeur**. Il faut une signature à côté (doc 05).
- Des « forks » post-quantiques non standard existent (anubis-rage…) : à éviter, ils sortent du format commun.

## 5. Les produits existants

| Famille | Exemples | Limite par rapport à notre objectif |
|---|---|---|
| MFT d'entreprise | MOVEit, GoAnywhere, Cleo, CrushFTP, Wing FTP, ShareFile | énorme surface (web, consoles, AS2, scripts) ; le serveur peut tout lire (il détient la clé quand il chiffre son disque) ; historique de failles (doc 02) |
| Serveur SFTP open source | SFTPGo (SFTP, FTPS, HTTPS, WebDAV, interface web) | très complet donc large surface ; avis de sécurité réguliers en 2026 ; le serveur voit les fichiers en clair |
| OpenSSH + `internal-sftp` + chroot | solution « artisanale » des administrateurs | solide, mais rien pour le chiffrement de bout en bout, ni pour les petites structures sans administrateur |
| Partage chiffré de bout en bout | Send et dérivés, Lufi, SkySend, sE2EEnd, Tresorit, Proton Drive | navigateur, liens partagés, pas de SFTP, pas de dépôt depuis les outils existants |

**L'espace libre** : un serveur SFTP compatible avec les outils de tout le monde, dont la partie exposée est OpenSSH
seul, qui **ne stocke jamais un fichier en clair** et n'en détient pas les clés, avec un client simple pour les
structures sans informaticien.

## 6. Le contexte réglementaire (détails doc 07)

- **Cyber Resilience Act** : obligation de signaler les vulnérabilités exploitées et les incidents graves depuis le
  11 septembre 2026 ; reste du règlement applicable le 11 décembre 2027 (SBOM, gestion des vulnérabilités, marquage CE).
- **NIS2 en France** : la loi « Résilience » a été définitivement adoptée par le Parlement les 14 et 15 décembre 2026.
  Plus de 15 000 organisations vont devoir relever leur niveau de sécurité, chaîne d'approvisionnement comprise : c'est
  la clientèle visée.

Sources : `sources.md`.

## Décembre 2026 : alerte sur la cryptographie classique (ajouté le 22/12, manqué le 21/12)

Remarque de Guillaume (22/12, 5 h 25) sur la veille de Google : en vérifiant, nous avons trouvé ce que la veille du
21/12 avait manqué.

- **Fin novembre 2026** : des chercheurs d'Anthropic et d'OpenAI ont trouvé, chacun de leur côté, des faiblesses dans
  les mathématiques de cryptographies qui protègent Internet. Méthodes non publiées ; algorithmes non nommés.
- **2 décembre** : la NSA recommande de passer au post-quantique sans attendre. Amazon, Anthropic, Apple, Cloudflare,
  Google, Microsoft, OpenAI et Oracle appuient par une déclaration commune. Les autorités américaines précisent :
  pas de menace immédiate et généralisée.
- **Ce que Plisur en retient** (prudence, rien n'étant publié) : traiter RSA et les courbes elliptiques comme
  suspects. La confidentialité de Plisur tient déjà sans elles : échanges hybrides ML-KEM, `age1pq`. **Les signatures,
  elles, ne reposent encore que sur Ed25519** : décision du 22/12 dans le doc 05.
- **3 décembre, Chrome** : à partir du 15/03/2027, Chrome cessera de faire confiance aux autorités de certification à
  clé ECDSA P-256 ; certificats de Merkle (MTC) annoncés pour début 2027.
- **Site web** : depuis Chrome 154 (octobre 2026), Chrome avertit avant d'ouvrir un site public en HTTP ; les
  certificats TLS publics durent au plus 200 jours depuis le 15/03/2026, 100 jours dès le 15/03/2027, 47 jours en 2029.

Sources : https://techcrunch.com/2026/12/05/openai-and-anthropic-say-newfound-cryptography-vulnerabilities-arent-an-immediate-threat/ ;
https://www.bleepingcomputer.com/news/security/google-chrome-to-block-ecdsa-p-256-ca-certs-amid-cryptography-warnings/ ;
https://blog.google/security/https-by-defau/ ; https://www.digicert.com/faq/tls-ssl-certificate-validity
