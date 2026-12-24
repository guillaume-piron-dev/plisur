## Quoi et pourquoi

<!-- Le changement, et le lot ou le ticket qu'il sert (ex. lot 1.6, #12). -->

## Exigences touchées

<!-- EXG-xx du docs/06, et la vérification qui les prouve. -->

## Vérifié

- [ ] `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace`
- [ ] banc de test rejoué si le serveur, `plisur-admin` ou la configuration d'OpenSSH change
- [ ] revue de sécurité (skill `revue-securite`) : entrées, chemins, secrets, erreurs
- [ ] `docs/decisions.md` et la documentation à jour
- [ ] chaque commit porteur d'un `Signed-off-by` (`git commit -s`, Developer Certificate of Origin ; `-S` en plus si vous avez une clé)
