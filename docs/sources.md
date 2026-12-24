# Sources (consultées le 21/12/2026)

## Failles des logiciels de transfert

- MOVEit, CVE-2023-34362 : https://www.rapid7.com/blog/post/ra-cve-2023-34362-analysis/ ; https://akamai.com/blog/security-research/moveit-sqli-zero-day-exploit-clop-ransomware
- GoAnywhere, CVE-2025-10035 : https://www.theregister.com/2025/09/26/an_apts_playground_goanywhere_perfect10/ ; https://www.securityweek.com/recent-fortra-goanywhere-mft-vulnerability-exploited-as-zero-day/
- Cleo, CVE-2024-50623 et CVE-2024-55956 : https://www.rapid7.com/blog/post/ra-cve-2024-55956-analysis/ ; https://thehackernews.com/2024/12/cleo-file-transfer-vulnerability-under.html
- CrushFTP, CVE-2025-54309 : https://www.bleepingcomputer.com/news/security/new-crushftp-zero-day-exploited-in-attacks-to-hijack-servers/ ; https://rapid7.com/blog/post/crushftp-zero-day-exploited-in-the-wild/
- CrushFTP, CVE-2025-31161 : https://outpost24.com/blog/crushftp-auth-bypass-vulnerability/ ; https://cert.europa.eu/publications/security-advisories/2025-015/
- CrushFTP, CVE-2024-4040 : https://www.bleepingcomputer.com/news/security/over-1-000-crushftp-servers-exposed-to-ongoing-hijack-attacks/
- Wing FTP, CVE-2025-47812 : https://nvd.nist.gov/vuln/detail/CVE-2025-47812 ; https://www.rcesecurity.com/2025/06/what-the-null-wing-ftp-server-rce-cve-2025-47812/
- Gladinet, CVE-2025-30406 : https://nvd.nist.gov/vuln/detail/CVE-2025-30406 ; CVE-2025-11371 : https://theregister.com/2025/10/10/zeroday_in_filesharing_software_leads/
- Panorama MFT 2025 : https://areteir.com/resources/managed-file-transfer-vulnerabilities-exploited
- FileZen, CVE-2026-25108 : https://www.helpnetsecurity.com/2026/02/25/cve-2026-25108-filezen-vulnerability-exploited/
- ShareFile, CVE-2026-2699 / CVE-2026-2701 (juillet 2026) : https://www.bankinfosecurity.com/progress-urges-sharefile-shutdown-over-credible-threat-a-32210
- SFTPGo : CVE-2025-24366 https://advisories.gitlab.com/golang/github.com/drakkan/sftpgo/CVE-2025-24366/ ; CVE-2026-30914 https://advisories.gitlab.com/golang/github.com/drakkan/sftpgo/CVE-2026-30914/ ; CVE-2026-30915 https://advisories.gitlab.com/golang/github.com/drakkan/sftpgo/v2/CVE-2026-30915/ ; CVE-2026-49244 https://advisories.gitlab.com/golang/github.com/drakkan/sftpgo/v2/CVE-2026-49244/ ; CVE-2026-103028 https://advisories.gitlab.com/golang/github.com/drakkan/sftpgo/v2/CVE-2026-103028/
- Erlang/OTP SSH, CVE-2025-32433 : https://www.openwall.com/lists/oss-security/2025/04/16/2 ; https://www.cybereason.com/blog/rce-vulnerability-erlang-otp
- OpenSSH regreSSHion, CVE-2024-6387 : https://www.qualys.com/2024/07/01/cve-2024-6387/regresshion.txt
- Terrapin, CVE-2023-48795 : https://terrapin-attack.com
- russh, avis 2026 : https://advisories.gitlab.com/cargo/russh/GHSA-f5v4-2wr6-hqmg/ ; https://advisories.gitlab.com/cargo/russh/GHSA-5xvq-cp9x-6p6r/ ; https://advisories.gitlab.com/cargo/russh/CVE-2026-68930/ ; https://advisories.gitlab.com/cargo/russh/CVE-2026-102821/

## SSH et post-quantique

- OpenSSH et le post-quantique : https://www.openssh.com/pq.html
- OpenSSH 10.0 : https://www.openssh.com/txt/release-10.0 ; OpenSSH 9.8 (`PerSourcePenalties`) : https://openssh.com/txt/release-9.8
- RFC 10042 (ML-KEM hybride pour SSH, août 2026) : https://www.rfc-editor.org/rfc/rfc10042.html
- ANSSI, recommandations OpenSSH : https://cyber.gouv.fr/sites/default/files/2014/01/NT_OpenSSH.pdf
- ANSSI, transition post-quantique de SSH : https://messervices.cyber.gouv.fr/documents-guides/transition_post_quantique_ssh_v2.pdf
- PuTTY 0.83 (ML-KEM) : https://lists.tartarus.org/pipermail/putty-announce/2025/000041.html
- WinSCP, historique : https://winscp.net/eng/docs/history
- FileZilla, post-quantique : https://trac.filezilla-project.org/ticket/13143 ; https://trac.filezilla-project.org/ticket/13207
- russh : https://docs.rs/crate/russh/0.66.0 ; https://github.com/Eugeny/russh

## Chiffrement de fichiers

- Spécification age : https://age-encryption.org/v1
- age (Go) : https://github.com/FiloSottile/age ; v1.3.0 (clés post-quantiques) https://pkg.go.dev/filippo.io/age@v1.3.0 ; v1.4.0 (post-quantique par défaut) https://newreleases.io/project/github/FiloSottile/age/release/v1.4.0
- rage (Rust) 0.13 : https://newreleases.io/project/github/str4d/rage/release/v0.13.0
- Filippo Valsorda, KEM et age post-quantique : https://words.filippo.io/post-quantum-age/

## Produits existants

- SFTPGo et alternatives : https://selfhostyourself.com/alternative-to/sendsafely
- SkySend : https://github.com/Skyfay/SkySend ; sE2EEnd : https://se2eend.github.io/

## Réglementation

- CRA, signalement : https://digital-strategy.ec.europa.eu/en/policies/cra-reporting ; https://www.goodwinlaw.com/en/insights/publications/2026/09/alerts-lifesciences-technology-preparing-for-eu-cyber-resilience-act ; https://www.techtarget.com/cybersecurity/feature/EU-Cyber-Resilience-Act-reporting-What-CISOs-need-to-know
- CRA, catégories : https://cms.law/en/int/legal-updates/does-the-eu-cyber-resilience-act-apply-to-your-product-scope-definitions-and-the-product-classification-system-explained ; règlement d'exécution (UE) 2025/2392 : https://eur-lex.europa.eu/eli/reg_impl/2025/2392/oj/eng
- NIS2 en France, loi Résilience adoptée : https://www.it-connect.fr/nis-2-loi-resilience-adoptee/ ; https://www.lemondeinformatique.fr/it-direction/nis-2-la-france-adopte-enfin-son-projet-de-loi-sur-la-cybersecurite
