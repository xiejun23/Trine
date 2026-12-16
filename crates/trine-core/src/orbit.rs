use crate::model::{DispatchKind, PlanetId, Satellite, SatelliteStatus, TrineSnapshot};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy)]
pub struct CameraState {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub paused: bool,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            yaw: -0.18,
            pitch: 0.16,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            paused: false,
        }
    }
}

impl CameraState {
    /// Enforce hard camera bounds so the orbital system can never drift off-screen or invert.
    pub fn clamp(&mut self, width: f32, height: f32) {
        self.pitch = self.pitch.clamp(-0.65, 0.85);
        self.zoom = self.zoom.clamp(0.65, 1.80);
        let max_pan_x = (width * 0.22).max(40.0);
        let max_pan_y = (height * 0.22).max(40.0);
        self.pan_x = self.pan_x.clamp(-max_pan_x, max_pan_x);
        self.pan_y = self.pan_y.clamp(-max_pan_y, max_pan_y);
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ProjectedPoint {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub scale: f32,
}

#[derive(Debug, Clone)]
pub struct ProjectedPlanet {
    pub id: PlanetId,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub radius_px: f32,
    pub scale: f32,
    pub remaining_pct: Option<f32>,
    pub active: bool,
    pub satellite_count: usize,
    pub primary_hex: String,
    pub accent_hex: String,
    /// Clamped label anchor so text never clips out of canvas bounds.
    pub label_x: f32,
    pub label_y: f32,
}

#[derive(Debug, Clone)]
pub struct ProjectedSatellite {
    pub id: String,
    pub planet: PlanetId,
    pub project_name: String,
    pub label: String,
    pub model: String,
    pub status: SatelliteStatus,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub radius_px: f32,
    pub bucket: usize,
    pub occluded: bool,
    pub color_hex: String,
    pub label_x: f32,
    pub label_y: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct StrokeSegment {
    pub ax: f32,
    pub ay: f32,
    pub bx: f32,
    pub by: f32,
    pub width: f32,
    pub alpha: f32,
    pub color_rgb: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct PulseDot {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub alpha: f32,
    pub color_rgb: u32,
}

#[derive(Debug, Clone, Default)]
pub struct DepthBucket {
    pub segments: Vec<StrokeSegment>,
    pub pulses: Vec<PulseDot>,
}

/// Complete single-frame 2.5D render plan produced from 3D orbital math.
/// Interleaving order: buckets[0] -> planets[0] -> buckets[1] -> planets[1] -> buckets[2] -> planets[2] -> buckets[3].
#[derive(Debug, Clone)]
pub struct OrbitFrame {
    pub width: f32,
    pub height: f32,
    pub planets: Vec<ProjectedPlanet>,
    pub satellites: Vec<ProjectedSatellite>,
    pub buckets: [DepthBucket; 4],
}

pub struct OrbitScene;

impl OrbitScene {
    pub fn build_frame(
        snapshot: &TrineSnapshot,
        camera: &CameraState,
        width: f32,
        height: f32,
        clock_secs: f32,
    ) -> OrbitFrame {
        let w = width.max(240.0);
        let h = height.max(200.0);
        let mut cam = *camera;
        cam.clamp(w, h);

        let sin_yaw = cam.yaw.sin();
        let cos_yaw = cam.yaw.cos();
        let sin_pitch = cam.pitch.sin();
        let cos_pitch = cam.pitch.cos();

        // 14% safe inset guarantees no planet or satellite ring drifts outside the canvas.
        let safe_w = w * 0.86;
        let safe_h = h * 0.86;
        let base_scale = (safe_w / 5.7).min(safe_h / 3.65) * cam.zoom * 9.0;

        let project = |v: [f32; 3]| -> ProjectedPoint {
            let cx = v[0] * cos_yaw + v[2] * sin_yaw;
            let z1 = -v[0] * sin_yaw + v[2] * cos_yaw;
            let cy = v[1] * cos_pitch - z1 * sin_pitch;
            let cz = v[1] * sin_pitch + z1 * cos_pitch;
            let scale = base_scale / (9.0 + cz).max(1.5);
            ProjectedPoint {
                x: w * 0.5 + cam.pan_x + cx * scale,
                y: h * 0.53 + cam.pan_y - cy * scale,
                z: cz,
                scale,
            }
        };

        // 1. Project the 3 planets and depth-sort back-to-front (largest z drawn first).
        let mut planets: Vec<ProjectedPlanet> = PlanetId::ALL
            .iter()
            .map(|&id| {
                let anchor = id.default_anchor();
                let p = project(anchor);
                let r_px = (id.default_radius() * p.scale).clamp(16.0, 92.0);
                let (prim, acc) = id.default_colors();
                let quota = snapshot.quotas.get(&id);
                let sat_count = snapshot
                    .satellites
                    .iter()
                    .filter(|s| s.planet == id && s.status == SatelliteStatus::Running)
                    .count();
                let label_x = p.x.clamp(56.0, (w - 56.0).max(56.0));
                let label_y = (p.y + r_px + 18.0).clamp(24.0, (h - 24.0).max(24.0));
                ProjectedPlanet {
                    id,
                    x: p.x,
                    y: p.y,
                    z: p.z,
                    radius_px: r_px,
                    scale: p.scale,
                    remaining_pct: quota.and_then(|q| q.remaining_pct),
                    active: sat_count > 0,
                    satellite_count: sat_count,
                    primary_hex: prim.to_string(),
                    accent_hex: acc.to_string(),
                    label_x,
                    label_y,
                }
            })
            .collect();

        planets.sort_by(|a, b| b.z.total_cmp(&a.z));

        let mut buckets: [DepthBucket; 4] = Default::default();

        let bucket_of = |z: f32, sorted: &[ProjectedPlanet]| -> usize {
            if z > sorted[0].z {
                0
            } else if z > sorted[1].z {
                1
            } else if z > sorted[2].z {
                2
            } else {
                3
            }
        };

        let is_occluded_by = |x: f32, y: f32, z: f32, sp: &ProjectedPlanet| -> bool {
            let dx = x - sp.x;
            let dy = y - sp.y;
            let r2 = sp.radius_px * sp.radius_px;
            let d2 = dx * dx + dy * dy;
            if d2 >= r2 {
                return false;
            }
            z > sp.z - (r2 - d2).sqrt() / sp.scale
        };

        let clip_out_of_circle = |in_x: f32,
                                  in_y: f32,
                                  out_x: f32,
                                  out_y: f32,
                                  sp: &ProjectedPlanet|
         -> Option<(f32, f32)> {
            let dx = out_x - in_x;
            let dy = out_y - in_y;
            let fx = in_x - sp.x;
            let fy = in_y - sp.y;
            let a = dx * dx + dy * dy;
            if a < 1e-6 {
                return None;
            }
            let b = 2.0 * (fx * dx + fy * dy);
            let c = fx * fx + fy * fy - sp.radius_px * sp.radius_px;
            let disc = b * b - 4.0 * a * c;
            if disc < 0.0 {
                return None;
            }
            let t = (-b + disc.sqrt()) / (2.0 * a);
            if t <= 0.0 || t >= 1.0 {
                return None;
            }
            Some((in_x + t * dx, in_y + t * dy))
        };

        let draw_curve = |buckets: &mut [DepthBucket; 4],
                          path: &dyn Fn(f32) -> [f32; 3],
                          color_rgb: u32,
                          alpha: f32,
                          width_px: f32,
                          dashed: bool,
                          samples: usize| {
            let mut prev = project(path(0.0));
            for i in 0..samples {
                let next = project(path((i + 1) as f32 / samples as f32));
                if dashed && (i % 4) >= 2 {
                    prev = next;
                    continue;
                }
                let mut ax = prev.x;
                let mut ay = prev.y;
                let mut bx = next.x;
                let mut by = next.y;
                let depth = (prev.z + next.z) * 0.5;
                let b_idx = bucket_of(depth, &planets);

                let mut hidden = false;
                for sp in planets.iter().take(b_idx) {
                    let occ_a = is_occluded_by(ax, ay, prev.z, sp);
                    let occ_b = is_occluded_by(bx, by, next.z, sp);
                    if occ_a && occ_b {
                        hidden = true;
                        break;
                    }
                    if occ_a {
                        if let Some((cx, cy)) = clip_out_of_circle(ax, ay, bx, by, sp) {
                            ax = cx;
                            ay = cy;
                        } else {
                            hidden = true;
                            break;
                        }
                    } else if occ_b {
                        if let Some((cx, cy)) = clip_out_of_circle(bx, by, ax, ay, sp) {
                            bx = cx;
                            by = cy;
                        } else {
                            hidden = true;
                            break;
                        }
                    } else if is_occluded_by((ax + bx) * 0.5, (ay + by) * 0.5, depth, sp) {
                        hidden = true;
                        break;
                    }
                }

                if !hidden {
                    let seg_alpha = alpha * if depth > 0.0 { 0.55 } else { 1.0 };
                    buckets[b_idx].segments.push(StrokeSegment {
                        ax,
                        ay,
                        bx,
                        by,
                        width: width_px,
                        alpha: seg_alpha,
                        color_rgb,
                    });
                }
                prev = next;
            }
        };

        // 2. Main equatorial reference ring.
        let hub_a = PlanetId::Hub.default_anchor();
        let main_orbit = |u: f32| -> [f32; 3] {
            let a = u * PI * 2.0;
            let z = 1.38 * a.sin();
            let tilt = PI / 10.0;
            [1.96 * a.cos(), hub_a[1] + z * tilt.sin(), z * tilt.cos()]
        };
        draw_curve(&mut buckets, &main_orbit, 0x3B475C, 0.34, 1.0, false, 72);

        // 3. Bezier handoff tracks between planets (Dispatch / Receipt / Consult).
        let a = PlanetId::Hub.default_anchor();
        let b = PlanetId::Executor.default_anchor();
        let c = PlanetId::Advisor.default_anchor();

        let dispatch_curve = |u: f32| bezier3(a, [b[0] * 0.5, b[1] + 0.34, b[2] * 0.5], b, u);
        let receipt_curve = |u: f32| bezier3(b, [b[0] * 0.5, b[1] - 0.32, b[2] * 0.5], a, u);
        let consult_curve = |u: f32| bezier3(a, [-0.28, (a[1] + c[1]) * 0.52, -0.16], c, u);

        let has_active_dispatch = snapshot
            .dispatches
            .iter()
            .any(|d| d.active && d.kind == DispatchKind::Dispatch);
        let has_active_receipt = snapshot
            .dispatches
            .iter()
            .any(|d| d.active && d.kind == DispatchKind::Receipt);
        let has_active_consult = snapshot
            .dispatches
            .iter()
            .any(|d| d.active && d.kind == DispatchKind::Consult);

        draw_curve(
            &mut buckets,
            &dispatch_curve,
            0x3B82F6,
            if has_active_dispatch { 0.80 } else { 0.22 },
            if has_active_dispatch { 1.6 } else { 1.0 },
            false,
            40,
        );
        draw_curve(
            &mut buckets,
            &receipt_curve,
            0x10B981,
            if has_active_receipt { 0.80 } else { 0.20 },
            if has_active_receipt { 1.5 } else { 1.0 },
            true,
            40,
        );
        draw_curve(
            &mut buckets,
            &consult_curve,
            0xE08B52,
            if has_active_consult { 0.85 } else { 0.20 },
            if has_active_consult { 1.6 } else { 1.0 },
            true,
            40,
        );

        // Animated light pulses traveling along active handoff arcs.
        let emit_pulse = |buckets: &mut [DepthBucket; 4],
                          curve: &dyn Fn(f32) -> [f32; 3],
                          color_rgb: u32,
                          speed: f32| {
            for k in 0..2 {
                let t = (clock_secs * speed + k as f32 * 0.5).fract();
                let pt = project(curve(t));
                let occ = planets
                    .iter()
                    .any(|sp| is_occluded_by(pt.x, pt.y, pt.z, sp));
                if !occ {
                    let b_idx = bucket_of(pt.z, &planets);
                    buckets[b_idx].pulses.push(PulseDot {
                        x: pt.x,
                        y: pt.y,
                        radius: 3.4,
                        alpha: 0.95,
                        color_rgb,
                    });
                }
            }
        };
        if has_active_dispatch {
            emit_pulse(&mut buckets, &dispatch_curve, 0x60A5FA, 0.32);
        }
        if has_active_receipt {
            emit_pulse(&mut buckets, &receipt_curve, 0x34D399, 0.28);
        }
        if has_active_consult {
            emit_pulse(&mut buckets, &consult_curve, 0xFBBF24, 0.24);
        }

        // 4. Orbiting Project Satellites around each planet (capped at 8 per planet).
        let mut satellites = Vec::new();
        for &planet_id in &PlanetId::ALL {
            let center = planet_id.default_anchor();
            let base_r = planet_id.default_radius();
            let (prim_hex, _) = planet_id.default_colors();
            let ring_rgb = parse_hex_rgb(prim_hex);

            let planet_sats: Vec<&Satellite> = snapshot
                .satellites
                .iter()
                .filter(|s| s.planet == planet_id)
                .take(8)
                .collect();

            if !planet_sats.is_empty() {
                let sat_ring_r = base_r + 0.30;
                let sat_ring = |u: f32| ring_point(center, sat_ring_r, 0.42, 0.22, u);
                draw_curve(&mut buckets, &sat_ring, ring_rgb, 0.36, 1.0, false, 48);
            }

            let count = planet_sats.len().max(1);
            for (idx, sat) in planet_sats.into_iter().enumerate() {
                let orbit_r = base_r + 0.30 + (idx % 2) as f32 * 0.08;
                let tilt = 0.42 + (idx % 3) as f32 * 0.16;
                let turn = 0.22 + (idx as f32) * 0.35;
                let speed = if sat.status == SatelliteStatus::Running {
                    0.075
                } else {
                    0.015
                };
                let phase = (idx as f32 / count as f32) + clock_secs * speed;
                let pos3 = ring_point(center, orbit_r, tilt, turn, phase.fract());
                let p = project(pos3);
                let b_idx = bucket_of(p.z, &planets);
                let occluded = planets
                    .iter()
                    .take(b_idx)
                    .any(|sp| is_occluded_by(p.x, p.y, p.z, sp));

                let label_x = (p.x + 10.0).clamp(44.0, (w - 64.0).max(44.0));
                let label_y = (p.y - 10.0).clamp(20.0, (h - 20.0).max(20.0));

                satellites.push(ProjectedSatellite {
                    id: sat.id.clone(),
                    planet: planet_id,
                    project_name: sat.project_name.clone(),
                    label: sat.label.clone(),
                    model: sat.model.clone(),
                    status: sat.status.clone(),
                    x: p.x,
                    y: p.y,
                    z: p.z,
                    radius_px: if sat.status == SatelliteStatus::Running {
                        5.2
                    } else {
                        4.0
                    },
                    bucket: b_idx,
                    occluded,
                    color_hex: prim_hex.to_string(),
                    label_x,
                    label_y,
                });
            }
        }

        OrbitFrame {
            width: w,
            height: h,
            planets,
            satellites,
            buckets,
        }
    }

    /// Hit-test a pointer position against satellites first, then planets.
    pub fn hit_test_satellite(frame: &OrbitFrame, x: f32, y: f32) -> Option<String> {
        let mut best: Option<(f32, &ProjectedSatellite)> = None;
        for sat in &frame.satellites {
            if sat.occluded {
                continue;
            }
            let dx = x - sat.x;
            let dy = y - sat.y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= sat.radius_px + 10.0 && best.is_none_or(|(d, _)| dist < d) {
                best = Some((dist, sat));
            }
        }
        best.map(|(_, s)| s.id.clone())
    }

    pub fn hit_test_planet(frame: &OrbitFrame, x: f32, y: f32) -> Option<PlanetId> {
        for p in frame.planets.iter().rev() {
            let dx = x - p.x;
            let dy = y - p.y;
            if dx * dx + dy * dy <= (p.radius_px + 6.0).powi(2) {
                return Some(p.id);
            }
        }
        None
    }
}

fn bezier3(a: [f32; 3], c: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let u = 1.0 - t;
    [
        u * u * a[0] + 2.0 * u * t * c[0] + t * t * b[0],
        u * u * a[1] + 2.0 * u * t * c[1] + t * t * b[1],
        u * u * a[2] + 2.0 * u * t * c[2] + t * t * b[2],
    ]
}

fn ring_point(center: [f32; 3], r: f32, tilt: f32, turn: f32, u: f32) -> [f32; 3] {
    let a = u * PI * 2.0;
    let x = r * a.cos();
    let z = r * a.sin();
    let y = z * tilt.sin();
    let zz = z * tilt.cos();
    [
        center[0] + x * turn.cos() - y * turn.sin(),
        center[1] + x * turn.sin() + y * turn.cos(),
        center[2] + zz,
    ]
}

pub fn parse_hex_rgb(hex: &str) -> u32 {
    let clean = hex.trim_start_matches('#');
    u32::from_str_radix(clean, 16).unwrap_or(0x3B82F6)
}
