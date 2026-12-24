//! Lecteur et écrivain de champs SSH (entiers gros-boutistes, chaînes préfixées par leur longueur).

use crate::ErreurDecodage;

/// Lit les champs d'un corps de paquet sans jamais paniquer.
pub(crate) struct Lecteur<'a> {
    reste: &'a [u8],
}

impl<'a> Lecteur<'a> {
    pub(crate) fn new(octets: &'a [u8]) -> Self {
        Self { reste: octets }
    }

    pub(crate) fn u8(&mut self) -> Result<u8, ErreurDecodage> {
        let (&b, reste) = self.reste.split_first().ok_or(ErreurDecodage::Tronque)?;
        self.reste = reste;
        Ok(b)
    }

    pub(crate) fn u32(&mut self) -> Result<u32, ErreurDecodage> {
        let (tete, reste) = self.reste.split_first_chunk::<4>().ok_or(ErreurDecodage::Tronque)?;
        self.reste = reste;
        Ok(u32::from_be_bytes(*tete))
    }

    pub(crate) fn u64(&mut self) -> Result<u64, ErreurDecodage> {
        let (tete, reste) = self.reste.split_first_chunk::<8>().ok_or(ErreurDecodage::Tronque)?;
        self.reste = reste;
        Ok(u64::from_be_bytes(*tete))
    }

    /// Chaîne d'octets d'au plus `max` octets ; la limite est vérifiée avant toute copie.
    pub(crate) fn octets(&mut self, max: usize) -> Result<&'a [u8], ErreurDecodage> {
        let n = usize::try_from(self.u32()?).map_err(|_| ErreurDecodage::Depassement)?;
        if n > max {
            return Err(ErreurDecodage::ChaineTropLongue);
        }
        let (chaine, reste) = self.reste.split_at_checked(n).ok_or(ErreurDecodage::Tronque)?;
        self.reste = reste;
        Ok(chaine)
    }

    /// Chaîne UTF-8 d'au plus `max` octets.
    pub(crate) fn texte(&mut self, max: usize) -> Result<String, ErreurDecodage> {
        let o = self.octets(max)?;
        std::str::from_utf8(o).map(str::to_owned).map_err(|_| ErreurDecodage::TexteInvalide)
    }

    pub(crate) fn fin(&self) -> Result<(), ErreurDecodage> {
        if self.reste.is_empty() { Ok(()) } else { Err(ErreurDecodage::OctetsEnTrop) }
    }

    pub(crate) fn vide(&self) -> bool {
        self.reste.is_empty()
    }
}

/// Construit un paquet complet (longueur + type + champs).
pub(crate) struct Ecrivain {
    tampon: Vec<u8>,
}

impl Ecrivain {
    pub(crate) fn new(type_paquet: u8) -> Self {
        let mut tampon = Vec::with_capacity(64);
        tampon.extend_from_slice(&[0, 0, 0, 0, type_paquet]);
        Self { tampon }
    }

    pub(crate) fn u8(&mut self, v: u8) -> &mut Self {
        self.tampon.push(v);
        self
    }

    pub(crate) fn u32(&mut self, v: u32) -> &mut Self {
        self.tampon.extend_from_slice(&v.to_be_bytes());
        self
    }

    pub(crate) fn u64(&mut self, v: u64) -> &mut Self {
        self.tampon.extend_from_slice(&v.to_be_bytes());
        self
    }

    /// Chaîne préfixée par sa longueur. Une chaîne de plus de 4 Gio n'est pas représentable : elle est refusée.
    pub(crate) fn octets(&mut self, v: &[u8]) -> Result<&mut Self, ErreurDecodage> {
        let n = u32::try_from(v.len()).map_err(|_| ErreurDecodage::Depassement)?;
        self.u32(n);
        self.tampon.extend_from_slice(v);
        Ok(self)
    }

    /// Termine le paquet en écrivant sa longueur en tête.
    pub(crate) fn finir(mut self) -> Result<Vec<u8>, ErreurDecodage> {
        let corps = self.tampon.len().checked_sub(4).ok_or(ErreurDecodage::Depassement)?;
        if corps > crate::TAILLE_MAX_PAQUET {
            return Err(ErreurDecodage::Depassement);
        }
        let n = u32::try_from(corps).map_err(|_| ErreurDecodage::Depassement)?;
        if let Some(tete) = self.tampon.first_chunk_mut::<4>() {
            *tete = n.to_be_bytes();
        }
        Ok(self.tampon)
    }
}
