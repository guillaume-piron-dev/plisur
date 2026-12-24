#!/bin/sh
# Graines de la cible « agent_ia » (fuzz/fuzz_targets/agent_ia.rs), précédées de l'octet qui choisit le lecteur :
# 0 une session MCP de plisur-mcp, 1 une réponse HTTP d'une IA locale, 2 un accusé ou une clé des accusés.
# Usage : sh fuzz/graines_agent_ia.sh ; écrit dans fuzz/corpus/agent_ia (ignoré par git), sans toucher aux graines
# déjà là.
set -eu
cd "$(dirname "$0")/.."
SORTIE=fuzz/corpus/agent_ia
mkdir -p "$SORTIE"
graine() { # graine <octet> <nom> : l'entrée standard, précédée de l'octet
  printf "\\$(printf '%03o' "$1")" > "$SORTIE/graine_$2"
  cat >> "$SORTIE/graine_$2"
}
INIT='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{"elicitation":{}},"clientInfo":{"name":"essai","version":"1"}}}'
ENVOI='{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"envoyer","arguments":{"contact":"cabinet","fichier":"facture.pdf","compte":"cabinet"}}}'
OUI='{"jsonrpc":"2.0","id":"plisur-confirmation-1","result":{"action":"accept","content":{"confirmer":true}}}'
NON='{"jsonrpc":"2.0","id":"plisur-confirmation-1","result":{"action":"decline"}}'
printf '%s\n%s\n%s\n' "$INIT" "$ENVOI" "$OUI" | graine 0 mcp_oui
printf '%s\n%s\n%s\n' "$INIT" "$ENVOI" "$NON" | graine 0 mcp_non
printf '%s\n{"jsonrpc":"2.0","method":"notifications/initialized"}\n{"jsonrpc":"2.0","id":3,"method":"tools/list"}\n{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"recevoir"}}\n{"jsonrpc":"2.0","id":5,"method":"ping"}\n' "$INIT" \
  | graine 0 mcp_liste
printf '%s\n%s\n{"jsonrpc":"2.0","id":9,"method":"ping"}\n{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2}}\n' "$INIT" "$ENVOI" \
  | graine 0 mcp_annule
corps='{"model":"m","message":{"role":"assistant","content":"{\"rangement\":\"factures\"}"},"done":true}'
printf 'HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: %s\r\n\r\n%s' "${#corps}" "$corps" | graine 1 ia_simple
printf 'HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n10\r\n{"message":{"con\r\n24\r\ntent":"{\\"rangement\\":\\"divers\\"}"}}\r\n0\r\n\r\n' | graine 1 ia_morceaux
printf 'HTTP/1.1 404 Not Found\r\nContent-Length: 15\r\n\r\nmodel not found' | graine 1 ia_absent
graine 2 accuse <<'F'
plisur-accuse v2
id: 0123456789abcdef0123456789abcdef
deposant: dupont
destinataire: cabinet
taille: 300000
sha256: 0000000000000000000000000000000000000000000000000000000000000000
sha256_manifeste: 0000000000000000000000000000000000000000000000000000000000000000
remis_le: 1766400000
journal: 1 0000000000000000000000000000000000000000000000000000000000000000
cle: plisur-accuses-hybride:AAAAAAAA
signature-ed25519: AAAA
signature-mldsa65: AAAA
F
printf 'plisur-accuses-hybride:AAAA\n' | graine 2 cle
echo "graines_agent_ia : $(find "$SORTIE" -name 'graine_*' | wc -l) graines dans $SORTIE"
