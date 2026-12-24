//! Une liaison dont on peut borner ce qu'elle reçoit : la bibliothèque SFTP garde en mémoire toute la liste d'un
//! dossier, et un serveur compromis peut ne jamais la finir. Au-delà de la borne, la lecture échoue et la session
//! s'arrête.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll, ready};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// Sans borne : un fichier peut faire des Gio, il va sur le disque.
const SANS: u64 = u64::MAX;

/// Ce qu'une [`Bornee`] peut encore recevoir, réglé depuis la connexion.
#[derive(Debug, Clone)]
pub(crate) struct Reste(Arc<AtomicU64>);

impl Reste {
    pub(crate) fn sans_borne() -> Self {
        Reste(Arc::new(AtomicU64::new(SANS)))
    }

    /// Pas plus de `octets` à partir de maintenant.
    pub(crate) fn borner(&self, octets: u64) {
        self.0.store(octets, Ordering::Relaxed);
    }

    /// Lève la borne ; vrai si elle avait été atteinte.
    pub(crate) fn lever(&self) -> bool {
        self.0.swap(SANS, Ordering::Relaxed) == 0
    }

    /// Compte `n` octets reçus ; faux s'ils dépassent la borne.
    fn compter(&self, n: u64) -> bool {
        match self.0.load(Ordering::Relaxed) {
            SANS => true,
            reste => {
                self.0.store(reste.saturating_sub(n), Ordering::Relaxed);
                n < reste
            }
        }
    }
}

/// La liaison `flux`, qui compte ce qu'elle reçoit.
pub(crate) struct Bornee<S> {
    pub(crate) flux: S,
    pub(crate) reste: Reste,
}

impl<S: AsyncRead + Unpin> AsyncRead for Bornee<S> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, tampon: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let moi = self.get_mut();
        let avant = tampon.filled().len();
        ready!(Pin::new(&mut moi.flux).poll_read(cx, tampon))?;
        let lus = u64::try_from(tampon.filled().len().saturating_sub(avant)).unwrap_or(u64::MAX);
        Poll::Ready(if moi.reste.compter(lus) { Ok(()) } else { Err(io::Error::other("réponse trop longue")) })
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Bornee<S> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, octets: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().flux).poll_write(cx, octets)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().flux).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().flux).poll_shutdown(cx)
    }
}
