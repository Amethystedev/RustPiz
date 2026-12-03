//! Lecture de l'animation dans l'aperçu (logique pure, horloge injectée).
//!
//! L'appelant fournit l'heure (ms, monotone : `Instant` côté coque,
//! valeurs arbitraires dans les tests) à chaque appel ; rien ne dépend de
//! l'horloge du système. Deux temps :
//! - le temps d'ANIMATION `u` (0 -> durée), qui avance pendant la lecture ;
//! - le temps de CHRONOLOGIE (celui de la timeline, qui décrit toujours la
//!   fermeture) : `u` en fermeture, `durée - u` en ouverture (la timeline
//!   est jouée à l'envers, comme dans RustPiz). La tête de lecture de la
//!   timeline affiche le temps de chronologie.
//!
//! En boucle, l'état final est tenu [`Lecture::pause_boucle_ms`] avant de
//! reprendre au début (on voit la fin de l'effet).

use rustpiz_rpfx::Sens;

/// Vitesses proposées.
pub const VITESSES: [f64; 5] = [0.1, 0.25, 0.5, 1.0, 2.0];

/// État de lecture.
#[derive(Debug, Clone, PartialEq)]
pub struct Lecture {
    duree_ms: f64,
    /// Temps d'animation courant (0 à durée).
    u_ms: f64,
    en_lecture: bool,
    pub boucle: bool,
    pub sens: Sens,
    vitesse: f64,
    /// Attente sur l'état final avant de reboucler (ms d'horloge).
    pub pause_boucle_ms: f64,
    /// Dernière heure vue pendant la lecture.
    derniere_heure: Option<f64>,
    /// Temps passé sur l'état final en boucle.
    attente_ms: f64,
}

impl Lecture {
    /// Lecture arrêtée au début, fermeture, vitesse 1, boucle active.
    pub fn new(duree_ms: f64) -> Lecture {
        Lecture {
            duree_ms: duree_valide(duree_ms),
            u_ms: 0.0,
            en_lecture: false,
            boucle: true,
            sens: Sens::Fermeture,
            vitesse: 1.0,
            pause_boucle_ms: 400.0,
            derniere_heure: None,
            attente_ms: 0.0,
        }
    }

    pub fn duree_ms(&self) -> f64 {
        self.duree_ms
    }

    pub fn en_lecture(&self) -> bool {
        self.en_lecture
    }

    pub fn vitesse(&self) -> f64 {
        self.vitesse
    }

    /// Temps d'animation (0 à durée).
    pub fn temps_animation_ms(&self) -> f64 {
        self.u_ms
    }

    /// Temps de la chronologie (fermeture) affiché par la timeline.
    pub fn temps_chronologie_ms(&self) -> f64 {
        match self.sens {
            Sens::Fermeture => self.u_ms,
            Sens::Ouverture => self.duree_ms - self.u_ms,
        }
    }

    /// Change la durée (effet modifié) : le temps est borné.
    pub fn definir_duree(&mut self, duree_ms: f64) {
        self.duree_ms = duree_valide(duree_ms);
        self.u_ms = self.u_ms.clamp(0.0, self.duree_ms);
    }

    /// Change la vitesse (bornée à 0,05..4 ; non finie : ignorée).
    pub fn definir_vitesse(&mut self, v: f64) {
        if v.is_finite() {
            self.vitesse = v.clamp(0.05, 4.0);
        }
    }

    /// Change le sens en gardant la position SUR LA TIMELINE.
    pub fn definir_sens(&mut self, sens: Sens) {
        if sens != self.sens {
            let t = self.temps_chronologie_ms();
            self.sens = sens;
            self.aller_chronologie(t);
        }
    }

    /// Lance la lecture à l'heure `maintenant` (depuis le début si l'on
    /// était à la fin).
    pub fn jouer(&mut self, maintenant: f64) {
        if self.u_ms >= self.duree_ms {
            self.u_ms = 0.0;
        }
        self.en_lecture = true;
        self.attente_ms = 0.0;
        self.derniere_heure = maintenant.is_finite().then_some(maintenant);
    }

    /// Met en pause (position conservée).
    pub fn pause(&mut self) {
        self.en_lecture = false;
        self.derniere_heure = None;
    }

    /// Lecture <-> pause.
    pub fn basculer(&mut self, maintenant: f64) {
        if self.en_lecture {
            self.pause();
        } else {
            self.jouer(maintenant);
        }
    }

    /// Place la tête au temps d'ANIMATION `u` (borné ; lecture conservée).
    pub fn aller_animation(&mut self, u_ms: f64) {
        if u_ms.is_finite() {
            self.u_ms = u_ms.clamp(0.0, self.duree_ms);
            self.attente_ms = 0.0;
        }
    }

    /// Place la tête au temps de CHRONOLOGIE `t` (glisser sur la timeline).
    pub fn aller_chronologie(&mut self, t_ms: f64) {
        if t_ms.is_finite() {
            let t = t_ms.clamp(0.0, self.duree_ms);
            self.aller_animation(match self.sens {
                Sens::Fermeture => t,
                Sens::Ouverture => self.duree_ms - t,
            });
        }
    }

    /// Début de l'animation.
    pub fn au_debut(&mut self) {
        self.aller_animation(0.0);
    }

    /// Fin de l'animation.
    pub fn a_la_fin(&mut self) {
        self.aller_animation(self.duree_ms);
    }

    /// Avance d'après l'heure `maintenant` ; renvoie vrai si l'affichage
    /// doit être redessiné. Une heure qui recule ou non finie n'avance
    /// rien (elle sert de nouvelle référence). Sans boucle, la lecture
    /// s'arrête à la fin.
    pub fn avancer(&mut self, maintenant: f64) -> bool {
        if !self.en_lecture || !maintenant.is_finite() {
            return false;
        }
        let Some(avant) = self.derniere_heure.replace(maintenant) else { return false };
        let dt = maintenant - avant;
        if dt <= 0.0 {
            return false;
        }
        let ancien = self.u_ms;
        if self.u_ms >= self.duree_ms {
            if !self.boucle {
                self.en_lecture = false;
                return false;
            }
            self.attente_ms += dt;
            if self.attente_ms >= self.pause_boucle_ms {
                let reste = (self.attente_ms - self.pause_boucle_ms) * self.vitesse;
                self.attente_ms = 0.0;
                self.u_ms = reste.min(self.duree_ms);
                return true;
            }
            return false;
        }
        self.u_ms += dt * self.vitesse;
        if self.u_ms >= self.duree_ms {
            // Le surplus compte dans l'attente de boucle.
            let surplus = (self.u_ms - self.duree_ms) / self.vitesse;
            self.u_ms = self.duree_ms;
            if self.boucle {
                self.attente_ms = surplus;
            } else {
                self.en_lecture = false;
            }
        }
        self.u_ms != ancien
    }
}

fn duree_valide(d: f64) -> f64 {
    if d.is_finite() && d > 0.0 {
        d.min(1.0e6)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_simple_sans_boucle() {
        let mut l = Lecture::new(400.0);
        l.boucle = false;
        assert!(!l.avancer(10.0), "à l'arrêt rien ne bouge");
        l.jouer(1000.0);
        assert!(l.en_lecture());
        assert!(l.avancer(1100.0));
        assert_eq!(l.temps_animation_ms(), 100.0);
        assert_eq!(l.temps_chronologie_ms(), 100.0);
        assert!(l.avancer(1500.0));
        assert_eq!(l.temps_animation_ms(), 400.0);
        assert!(!l.en_lecture(), "arrêt à la fin");
        // Rejouer depuis la fin repart du début.
        l.jouer(2000.0);
        assert_eq!(l.temps_animation_ms(), 0.0);
    }

    #[test]
    fn ouverture_inverse_la_chronologie() {
        let mut l = Lecture::new(400.0);
        l.sens = Sens::Ouverture;
        assert_eq!(l.temps_chronologie_ms(), 400.0);
        l.jouer(0.0);
        l.avancer(100.0);
        assert_eq!(l.temps_chronologie_ms(), 300.0);
        // Changer de sens garde la position sur la timeline.
        l.definir_sens(Sens::Fermeture);
        assert_eq!(l.temps_chronologie_ms(), 300.0);
        assert_eq!(l.temps_animation_ms(), 300.0);
        l.definir_sens(Sens::Ouverture);
        assert_eq!(l.temps_animation_ms(), 100.0);
        l.aller_chronologie(50.0);
        assert_eq!(l.temps_animation_ms(), 350.0);
    }

    #[test]
    fn boucle_avec_attente() {
        let mut l = Lecture::new(100.0);
        l.pause_boucle_ms = 50.0;
        l.jouer(0.0);
        assert!(l.avancer(120.0));
        assert_eq!(l.temps_animation_ms(), 100.0);
        assert!(l.en_lecture());
        // 20 ms de surplus + 20 : encore en attente.
        assert!(!l.avancer(140.0));
        assert_eq!(l.temps_animation_ms(), 100.0);
        // Attente dépassée de 10 ms : reprise au début + 10.
        assert!(l.avancer(160.0));
        assert!((l.temps_animation_ms() - 10.0).abs() < 1e-9);
    }

    #[test]
    fn vitesse_et_horloge_anormale() {
        let mut l = Lecture::new(1000.0);
        l.definir_vitesse(0.25);
        l.jouer(0.0);
        l.avancer(400.0);
        assert_eq!(l.temps_animation_ms(), 100.0);
        // Horloge qui recule : nouvelle référence, rien n'avance.
        assert!(!l.avancer(300.0));
        assert_eq!(l.temps_animation_ms(), 100.0);
        assert!(l.avancer(340.0));
        assert_eq!(l.temps_animation_ms(), 110.0);
        assert!(!l.avancer(f64::NAN));
        l.definir_vitesse(f64::INFINITY);
        assert_eq!(l.vitesse(), 0.25);
        l.definir_vitesse(100.0);
        assert_eq!(l.vitesse(), 4.0);
        l.basculer(500.0);
        assert!(!l.en_lecture());
        l.basculer(600.0);
        assert!(l.en_lecture());
        for v in VITESSES {
            l.definir_vitesse(v);
            assert_eq!(l.vitesse(), v);
        }
    }

    #[test]
    fn positionnement_borne() {
        let mut l = Lecture::new(200.0);
        l.aller_animation(-5.0);
        assert_eq!(l.temps_animation_ms(), 0.0);
        l.aller_animation(1e9);
        assert_eq!(l.temps_animation_ms(), 200.0);
        l.aller_animation(f64::NAN);
        assert_eq!(l.temps_animation_ms(), 200.0);
        l.definir_duree(100.0);
        assert_eq!(l.temps_animation_ms(), 100.0);
        l.au_debut();
        assert_eq!(l.temps_animation_ms(), 0.0);
        l.a_la_fin();
        assert_eq!(l.temps_animation_ms(), 100.0);
        let mut vide = Lecture::new(f64::NAN);
        assert_eq!(vide.duree_ms(), 0.0);
        vide.jouer(0.0);
        assert!(!vide.avancer(10.0));
        let mut z = Lecture::new(0.0);
        z.boucle = false;
        z.jouer(0.0);
        z.avancer(5.0);
        assert!(!z.en_lecture());
    }
}
