//! Décor à portée du drone pendant un sous-pas, lu une seule fois dans les arbres.
use crate::piece::Piece;
use crate::world::Fixed;
use arrayvec::ArrayVec;
use parry3d_f64::bounding_volume::{Aabb, BoundingVolume};

/// Au-delà, les arbres sont relus à chaque question : plus lent, mais rien n'est oublié.
const MAX_PIECES: usize = 256;

/// Près de 50 Ko : à remplir sur place, la copier coûterait plus cher que le calcul.
pub(crate) type Pieces = ArrayVec<(Aabb, Piece), MAX_PIECES>;

pub(crate) struct Nearby<'a> {
    world: &'a Fixed,
    area: Aabb,
    pieces: &'a Pieces,
    complete: bool,
}

impl<'a> Nearby<'a> {
    /// `pieces`, vide, garde les morceaux trouvés.
    pub fn new(world: &'a Fixed, area: Aabb, pieces: &'a mut Pieces) -> Self {
        let complete = world.visit(&area, |piece| {
            pieces.try_push((piece.bounds(), *piece)).is_ok()
        });
        Self {
            world,
            area,
            pieces,
            complete,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Restitution et frottement.
    pub fn material(&self, piece: &Piece) -> (f64, f64) {
        self.world.material(piece)
    }

    /// Même contrat que `Fixed::visit`.
    pub fn visit(&self, area: &Aabb, mut visit: impl FnMut(&Piece) -> bool) -> bool {
        if !self.complete || !self.area.contains(area) {
            return self.world.visit(area, visit);
        }
        self.pieces
            .iter()
            .filter(|(bounds, _)| bounds.intersects(area))
            .all(|(_, piece)| visit(piece))
    }
}
