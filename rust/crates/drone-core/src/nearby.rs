//! Décor à portée du drone pendant un sous-pas, lu une seule fois dans les arbres.
use crate::piece::Piece;
use crate::world::Fixed;
use arrayvec::ArrayVec;
use parry3d_f64::bounding_volume::{Aabb, BoundingVolume};

/// Au-delà, les arbres sont relus à chaque question : plus lent, mais rien n'est oublié.
const MAX_PIECES: usize = 256;

pub(crate) struct Nearby<'a> {
    world: &'a Fixed,
    area: Aabb,
    pieces: ArrayVec<(Aabb, Piece), MAX_PIECES>,
    complete: bool,
}

impl<'a> Nearby<'a> {
    pub fn new(world: &'a Fixed, area: Aabb) -> Self {
        let mut pieces = ArrayVec::new();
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
