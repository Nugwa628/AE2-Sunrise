//! Quantum Armor's worn 3D model on the engine's own humanoid renderer, for builds without GeckoLib.

/// With GeckoLib `render.rs` draws the set, so there is nothing to register here.
#[cfg(feature = "geckolib")]
pub(crate) fn register(_r: &mut dyn mod_api::Registrar) {}

#[cfg(not(feature = "geckolib"))]
pub(crate) use worn::register;

#[cfg(not(feature = "geckolib"))]
mod worn {
    use crate::addons::advanced_ae::armor::wire::{CARDS, PIECES, installed};
    use crate::api::player::{PlayerHooks, register_player_hooks};
    use mod_api::serde_json::{Map, Value};
    use mod_api::{
        ArmorModelRef, ClientHost, ClientItemExtensions, ClientItemExtensionsRegistrar, EquipmentLayer, EquipmentLayerType, ItemKey,
        ItemStack, ItemStackView, ModelPart, ModelPolygon, ModelVertex, PartPose, RegisterClientItemExtensionsEvent, Registrar,
    };
    use std::sync::{Arc, OnceLock};

    /// The same geometry GeckoLib draws.
    const GEO: &str = include_str!("../../../../assets/advanced_ae/geckolib/models/armor/quantum_armor.geo.json");
    /// Upstream shows it only under an Iris shader pack.
    const HUD_BONE: &str = "hud";
    /// Shown with the Strength Card installed.
    const BLADE_BONES: [&str; 2] = ["blade_left", "blade_right"];
    /// A Bedrock model's y runs up from the feet, a `ModelPart`'s down from the neck.
    const NECK_HEIGHT: f32 = 24.0;

    static ITEMS: OnceLock<[ItemKey; 4]> = OnceLock::new();

    /// Called by `armor::register`.
    pub(crate) fn register(r: &mut dyn Registrar) {
        ITEMS.get_or_init(|| PIECES.map(|(id, _, _)| r.item_key(id)));
        register_player_hooks(&WornModels);
    }

    struct WornModels;

    impl PlayerHooks for WornModels {
        fn client_item_extensions(&self, event: &mut RegisterClientItemExtensionsEvent<'_>) {
            let items = *ITEMS.get().expect("register stored the armor items");
            if let Err(e) = register_all(&mut *event.extensions, items) {
                eprintln!("[advanced_ae] Quantum Armor keeps the vanilla worn model: {e}");
            }
        }
    }

    /// The five fixed models, each a tree of the humanoid parts the engine poses.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Shape {
        Helmet,
        Chestplate,
        ChestplateBlades,
        Leggings,
        Boots,
    }

    impl Shape {
        const ALL: [Self; 5] = [Self::Helmet, Self::Chestplate, Self::ChestplateBlades, Self::Leggings, Self::Boots];

        fn name(self) -> &'static str {
            match self {
                Self::Helmet => "advanced_ae:armor/quantum_helmet",
                Self::Chestplate => "advanced_ae:armor/quantum_chestplate",
                Self::ChestplateBlades => "advanced_ae:armor/quantum_chestplate_blades",
                Self::Leggings => "advanced_ae:armor/quantum_leggings",
                Self::Boots => "advanced_ae:armor/quantum_boots",
            }
        }

        /// (humanoid part the engine poses, upstream armor bone drawn on it).
        fn mounts(self) -> &'static [(&'static str, &'static str)] {
            match self {
                Self::Helmet => &[("head", "armorHead")],
                Self::Chestplate | Self::ChestplateBlades => {
                    &[("body", "armorBody"), ("right_arm", "armorRightArm"), ("left_arm", "armorLeftArm")]
                }
                Self::Leggings => &[("left_leg", "armorLeftLeg"), ("right_leg", "armorRightLeg")],
                Self::Boots => &[("left_leg", "armorLeftBoot"), ("right_leg", "armorRightBoot")],
            }
        }

        fn shows(self, bone: &str) -> bool {
            if bone == HUD_BONE {
                return false;
            }
            self == Self::ChestplateBlades || !BLADE_BONES.contains(&bone)
        }
    }

    /// Where `HumanoidModel` rests each part, in texels; the engine copies the live pose over it.
    fn rest(part: &str) -> [f32; 3] {
        match part {
            "right_arm" => [-5.0, 2.0, 0.0],
            "left_arm" => [5.0, 2.0, 0.0],
            "right_leg" => [-1.9, 12.0, 0.0],
            "left_leg" => [1.9, 12.0, 0.0],
            _ => [0.0; 3],
        }
    }

    /// Faces in the order of `Cube::corners`, as GeckoLib draws them (four corners, top right first).
    const FACES: [(&str, [usize; 4]); 6] = [
        ("west", [3, 2, 0, 1]),
        ("east", [4, 5, 7, 6]),
        ("north", [2, 4, 6, 0]),
        ("south", [5, 3, 1, 7]),
        ("up", [3, 5, 4, 2]),
        ("down", [0, 6, 7, 1]),
    ];

    #[derive(Debug)]
    struct FaceUv {
        name: &'static str,
        /// Top left corner in texels.
        uv: [f32; 2],
        /// Width and height in texels, negative for a flipped face.
        size: [f32; 2],
    }

    #[derive(Debug)]
    struct Cube {
        origin: [f32; 3],
        size: [f32; 3],
        inflate: f32,
        pivot: [f32; 3],
        /// Bedrock degrees about x, y and z.
        rotation: [f32; 3],
        faces: Vec<FaceUv>,
    }

    #[derive(Debug)]
    struct Bone {
        name: String,
        parent: Option<String>,
        cubes: Vec<Cube>,
    }

    #[derive(Debug)]
    struct Geometry {
        /// Texture width and height in texels.
        texture: [f32; 2],
        bones: Vec<Bone>,
    }

    fn vec3(v: Option<&Value>, what: &str) -> Result<[f32; 3], String> {
        let Some(v) = v else { return Ok([0.0; 3]) };
        let list = v.as_array().filter(|a| a.len() == 3).ok_or_else(|| format!("{what} is not three numbers"))?;
        let mut out = [0.0; 3];
        for (slot, n) in out.iter_mut().zip(list) {
            *slot = n.as_f64().ok_or_else(|| format!("{what} is not three numbers"))? as f32;
        }
        Ok(out)
    }

    fn pair(v: Option<&Value>, what: &str) -> Result<[f32; 2], String> {
        let list = v.and_then(Value::as_array).filter(|a| a.len() == 2).ok_or_else(|| format!("{what} is not two numbers"))?;
        let n = |i: usize| list[i].as_f64().map(|n| n as f32).ok_or_else(|| format!("{what} is not two numbers"));
        Ok([n(0)?, n(1)?])
    }

    fn refuse(obj: &Map<String, Value>, keys: &[&str], what: &str) -> Result<(), String> {
        match keys.iter().find(|k| obj.contains_key(**k)) {
            Some(key) => Err(format!("{what} uses `{key}`, which the vanilla model does not convert")),
            None => Ok(()),
        }
    }

    fn parse_cube(v: &Value, bone: &str) -> Result<Cube, String> {
        let obj = v.as_object().ok_or_else(|| format!("a cube of {bone} is not an object"))?;
        let what = format!("a cube of {bone}");
        refuse(obj, &["mirror"], &what)?;
        let uv = obj.get("uv").and_then(Value::as_object).ok_or_else(|| format!("{what} has no per-face uv"))?;
        let mut faces = Vec::new();
        for (name, face) in uv {
            let name = FACES.iter().map(|(n, _)| *n).find(|n| n == name).ok_or_else(|| format!("{what} has a uv for `{name}`"))?;
            let face = face.as_object().ok_or_else(|| format!("{what} has a malformed {name} uv"))?;
            refuse(face, &["uv_rotation"], &what)?;
            faces.push(FaceUv { name, uv: pair(face.get("uv"), "uv")?, size: pair(face.get("uv_size"), "uv_size")? });
        }
        Ok(Cube {
            origin: vec3(obj.get("origin"), "origin")?,
            size: vec3(obj.get("size"), "size")?,
            inflate: obj.get("inflate").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            pivot: vec3(obj.get("pivot"), "pivot")?,
            rotation: vec3(obj.get("rotation"), "rotation")?,
            faces,
        })
    }

    fn parse_geometry(json: &str) -> Result<Geometry, String> {
        let root: Value = mod_api::serde_json::from_str(json).map_err(|e| e.to_string())?;
        let geometry = root.pointer("/minecraft:geometry/0").ok_or("no geometry")?;
        let size = |key: &str| geometry.pointer(&format!("/description/{key}")).and_then(Value::as_f64).filter(|n| *n > 0.0);
        let texture = [size("texture_width").ok_or("no texture_width")? as f32, size("texture_height").ok_or("no texture_height")? as f32];
        let mut bones = Vec::new();
        for bone in geometry.get("bones").and_then(Value::as_array).ok_or("no bones")? {
            let obj = bone.as_object().ok_or("a bone is not an object")?;
            let name = obj.get("name").and_then(Value::as_str).ok_or("a bone has no name")?.to_owned();
            refuse(obj, &["rotation", "mirror", "inflate"], &format!("bone {name}"))?;
            let cubes = obj.get("cubes").and_then(Value::as_array).map_or(Ok(Vec::new()), |c| c.iter().map(|c| parse_cube(c, &name)).collect())?;
            bones.push(Bone { name, parent: obj.get("parent").and_then(Value::as_str).map(str::to_owned), cubes });
        }
        Ok(Geometry { texture, bones })
    }

    /// Bedrock point to the `ModelPart` frame: y runs down from the neck.
    fn to_part_frame(p: [f32; 3]) -> [f32; 3] {
        [p[0], NECK_HEIGHT - p[1], p[2]]
    }

    /// `Rz · Ry · Rx` about `pivot`, in degrees: GeckoLib's order and signs, which come out as the plain angles in a y-down frame.
    fn rotate(p: [f32; 3], pivot: [f32; 3], degrees: [f32; 3]) -> [f32; 3] {
        let [mut x, mut y, mut z] = [p[0] - pivot[0], p[1] - pivot[1], p[2] - pivot[2]];
        let [rx, ry, rz] = degrees.map(f32::to_radians);
        (y, z) = (y * rx.cos() - z * rx.sin(), y * rx.sin() + z * rx.cos());
        (z, x) = (z * ry.cos() - x * ry.sin(), z * ry.sin() + x * ry.cos());
        (x, y) = (x * rz.cos() - y * rz.sin(), x * rz.sin() + y * rz.cos());
        [x + pivot[0], y + pivot[1], z + pivot[2]]
    }

    impl Cube {
        /// The eight corners as GeckoLib names them (bottom/top, left/right, back/front), in the `ModelPart` frame with the cube's turn applied.
        fn corners(&self) -> [[f32; 3]; 8] {
            let [ox, oy, oz] = self.origin;
            let [sx, sy, sz] = self.size;
            let g = self.inflate;
            // GeckoLib counts x from the far side, so its "left" corners (x0 there) are the cube's greatest x here.
            let (x0, x1) = (ox - g, ox + sx + g);
            let (y0, y1) = (oy - g, oy + sy + g);
            let (z0, z1) = (oz - g, oz + sz + g);
            let pivot = to_part_frame(self.pivot);
            [
                [x1, y0, z0],
                [x1, y0, z1],
                [x1, y1, z0],
                [x1, y1, z1],
                [x0, y1, z0],
                [x0, y1, z1],
                [x0, y0, z0],
                [x0, y0, z1],
            ]
            .map(|c| rotate(to_part_frame(c), pivot, self.rotation))
        }

        fn is_flat(&self, face: &str) -> bool {
            let [x, y, z] = self.size;
            match () {
                _ if x == 0.0 => !matches!(face, "west" | "east"),
                _ if y == 0.0 => !matches!(face, "up" | "down"),
                _ if z == 0.0 => !matches!(face, "north" | "south"),
                _ => false,
            }
        }

        /// Faces in `ModelPart` texels about `rest`, their UVs 0 to 1 over the texture as `ModelPart.Polygon` bakes them.
        fn polygons(&self, texture: [f32; 2], rest: [f32; 3]) -> Vec<ModelPolygon> {
            let corners = self.corners();
            let mut out = Vec::new();
            for face in &self.faces {
                if self.is_flat(face.name) {
                    continue;
                }
                let at = FACES.iter().find(|(n, _)| *n == face.name).expect("parse checked the face name").1;
                let [u0, v0] = face.uv;
                let (u1, v1) = (u0 + face.size[0], v0 + face.size[1]);
                // GeckoLib's pairs: the first corner takes the far u, the second the near.
                let uv = [(u1, v0), (u0, v0), (u0, v1), (u1, v1)];
                let vertices = std::array::from_fn(|k| {
                    let c = corners[at[k]];
                    ModelVertex::new([c[0] - rest[0], c[1] - rest[1], c[2] - rest[2]], uv[k].0 / texture[0], uv[k].1 / texture[1])
                });
                out.push(ModelPolygon::new(vertices, normal(&vertices)));
            }
            out
        }
    }

    /// The outward normal of a face wound as `ModelPart.Polygon` winds them.
    fn normal(v: &[ModelVertex; 4]) -> [f32; 3] {
        let d = |a: usize, b: usize| std::array::from_fn::<f32, 3, _>(|i| v[b].pos[i] - v[a].pos[i]);
        let (a, b) = (d(0, 1), d(1, 2));
        let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let len = n.iter().map(|c| c * c).sum::<f32>().sqrt();
        n.map(|c| c / len)
    }

    impl Geometry {
        fn bone(&self, name: &str) -> Result<&Bone, String> {
            self.bones.iter().find(|b| b.name == name).ok_or_else(|| format!("the model has no bone {name}"))
        }

        /// A bone and its shown descendants, all in one frame: the armor bones carry no turn of their own.
        fn part(&self, bone: &Bone, shape: Shape, rest: [f32; 3]) -> ModelPart {
            let polygons = bone.cubes.iter().flat_map(|c| c.polygons(self.texture, rest)).collect();
            let children = self
                .bones
                .iter()
                .filter(|b| b.parent.as_deref() == Some(&bone.name) && shape.shows(&b.name))
                .map(|b| (b.name.clone(), self.part(b, shape, rest)))
                .collect();
            ModelPart::new(polygons, children, PartPose::ZERO)
        }

        fn tree(&self, shape: Shape) -> Result<ModelPart, String> {
            let parts = shape
                .mounts()
                .iter()
                .map(|&(part, bone)| Ok((part.to_owned(), self.part(self.bone(bone)?, shape, rest(part)))))
                .collect::<Result<_, String>>()?;
            Ok(ModelPart::new(Vec::new(), parts, PartPose::ZERO))
        }
    }

    /// The model a piece shows: its plain tree, or the blades' with the Strength Card installed.
    struct Provider {
        plain: ArmorModelRef,
        blades: Option<ArmorModelRef>,
    }

    fn strength_installed(worn: &ItemStack) -> bool {
        installed(worn).iter().any(|(card, _)| CARDS[*card].key == "STRENGTH")
    }

    impl Provider {
        fn pick(&self, worn: &ItemStack) -> ArmorModelRef {
            match self.blades {
                Some(blades) if strength_installed(worn) => blades,
                _ => self.plain,
            }
        }
    }

    impl ClientItemExtensions for Provider {
        fn armor_layer_model(
            &self,
            _host: &dyn ClientHost,
            stack: &ItemStackView<'_>,
            _layer_type: EquipmentLayerType,
            _layer: &EquipmentLayer<'_>,
            _index: u32,
        ) -> ArmorModelRef {
            match self.blades {
                None => self.plain,
                Some(_) => stack.project().map_or(self.plain, |worn| self.pick(&worn)),
            }
        }
    }

    /// Bakes the five trees and attaches one provider to each piece, in `PIECES` order.
    fn register_all(ex: &mut dyn ClientItemExtensionsRegistrar, items: [ItemKey; 4]) -> Result<(), String> {
        let geometry = parse_geometry(GEO)?;
        let mut model = |shape: Shape| ex.register_model(shape.name(), &geometry.tree(shape)?);
        let providers = [
            Provider { plain: model(Shape::Helmet)?, blades: None },
            Provider { plain: model(Shape::Chestplate)?, blades: Some(model(Shape::ChestplateBlades)?) },
            Provider { plain: model(Shape::Leggings)?, blades: None },
            Provider { plain: model(Shape::Boots)?, blades: None },
        ];
        for (item, provider) in items.into_iter().zip(providers) {
            ex.client_item_extensions(item, Arc::new(provider))?;
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::addons::advanced_ae::armor::wire::{Installed, set_installed};

        fn geometry() -> Geometry {
            parse_geometry(GEO).unwrap()
        }

        fn json() -> Value {
            mod_api::serde_json::from_str(GEO).unwrap()
        }

        fn cube(origin: [f32; 3], size: [f32; 3], pivot: [f32; 3], rotation: [f32; 3]) -> Cube {
            let face = |name| FaceUv { name, uv: [8.0, 16.0], size: [4.0, -2.0] };
            Cube { origin, size, inflate: 0.0, pivot, rotation, faces: FACES.iter().map(|(n, _)| face(*n)).collect() }
        }

        fn bounds(polygons: &[ModelPolygon]) -> ([f32; 3], [f32; 3]) {
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            for v in polygons.iter().flat_map(|p| p.vertices) {
                for i in 0..3 {
                    lo[i] = lo[i].min(v.pos[i]);
                    hi[i] = hi[i].max(v.pos[i]);
                }
            }
            (lo, hi)
        }

        fn near(a: [f32; 3], b: [f32; 3]) {
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4), "{a:?} != {b:?}");
        }

        fn all_polygons(part: &ModelPart) -> Vec<ModelPolygon> {
            let mut out = part.polygons.clone();
            for (_, child) in part.children() {
                out.extend(all_polygons(child));
            }
            out
        }

        /// The faces upstream's Bedrock file asks for, by bone, counted from the JSON alone.
        fn faces_in(bone: &str) -> usize {
            let root = json();
            let bones = root.pointer("/minecraft:geometry/0/bones").unwrap().as_array().unwrap();
            let named = |n: &str| bones.iter().find(|b| b["name"] == n).unwrap();
            let own = |n: &str| -> usize { named(n)["cubes"].as_array().map_or(0, |c| c.iter().map(|c| c["uv"].as_object().unwrap().len()).sum()) };
            let mut total = own(bone);
            let mut pending = vec![bone.to_owned()];
            while let Some(parent) = pending.pop() {
                for b in bones.iter().filter(|b| b["parent"] == parent.as_str()) {
                    let name = b["name"].as_str().unwrap();
                    if name != HUD_BONE && !BLADE_BONES.contains(&name) {
                        total += own(name);
                        pending.push(name.to_owned());
                    }
                }
            }
            total
        }

        #[test]
        fn the_geo_file_parses_into_its_bones_and_cubes() {
            let geo = geometry();
            assert_eq!(geo.texture, [128.0, 128.0]);
            let root = json();
            let raw = root.pointer("/minecraft:geometry/0/bones").unwrap().as_array().unwrap();
            assert_eq!(geo.bones.len(), raw.len());
            for (bone, raw) in geo.bones.iter().zip(raw) {
                assert_eq!(bone.cubes.len(), raw["cubes"].as_array().map_or(0, Vec::len), "{}", bone.name);
            }
            let cubes = |name: &str| geo.bone(name).unwrap().cubes.len();
            assert_eq!((cubes("armorHead"), cubes("armorBody"), cubes("blade_left"), cubes("armorRightBoot")), (16, 24, 8, 1));
            assert_eq!(geo.bone("scarf").unwrap().parent.as_deref(), Some("armorBody"));
        }

        #[test]
        fn unsupported_geo_features_are_refused_not_skipped() {
            let bone = |extra: &str| format!(r#"{{"minecraft:geometry":[{{"description":{{"texture_width":16,"texture_height":16}},"bones":[{{"name":"b",{extra}}}]}}]}}"#);
            assert!(parse_geometry(&bone(r#""cubes":[]"#)).is_ok());
            assert!(parse_geometry(&bone(r#""rotation":[0,0,5],"cubes":[]"#)).unwrap_err().contains("rotation"));
            assert!(parse_geometry(&bone(r#""cubes":[{"origin":[0,0,0],"size":[1,1,1],"uv":[0,0]}]"#)).unwrap_err().contains("per-face"));
            assert!(parse_geometry(&bone(r#""cubes":[{"origin":[0,0,0],"size":[1,1,1],"mirror":true,"uv":{}}]"#)).unwrap_err().contains("mirror"));
            let rotated = r#""cubes":[{"origin":[0,0,0],"size":[1,1,1],"uv":{"north":{"uv":[0,0],"uv_size":[1,1],"uv_rotation":90}}}]"#;
            assert!(parse_geometry(&bone(rotated)).unwrap_err().contains("uv_rotation"));
        }

        #[test]
        fn a_bedrock_cube_lands_where_vanilla_puts_the_head_cube() {
            // Upstream's head origin [-4, 24, -4] is vanilla's addBox(-4, -8, -4, 8, 8, 8) at the neck.
            let head = cube([-4.0, 24.0, -4.0], [8.0, 8.0, 8.0], [0.0; 3], [0.0; 3]);
            let (lo, hi) = bounds(&head.polygons([64.0, 64.0], [0.0; 3]));
            near(lo, [-4.0, -8.0, -4.0]);
            near(hi, [4.0, 0.0, 4.0]);
            let (lo, hi) = bounds(&head.polygons([64.0, 64.0], [5.0, 2.0, 0.0]));
            near(lo, [-9.0, -10.0, -4.0]);
            near(hi, [-1.0, -2.0, 4.0]);
        }

        #[test]
        fn faces_take_their_uvs_from_the_geo_as_fractions_of_the_texture() {
            let c = Cube { faces: vec![FaceUv { name: "north", uv: [84.0, 84.0], size: [18.0, 2.0] }], ..cube([0.0; 3], [8.0, 8.0, 8.0], [0.0; 3], [0.0; 3]) };
            let [poly] = c.polygons([128.0, 128.0], [0.0; 3]).try_into().unwrap();
            let uv = poly.vertices.map(|v| [v.u, v.v]);
            let (u0, u1, v0, v1) = (84.0 / 128.0, 102.0 / 128.0, 84.0 / 128.0, 86.0 / 128.0);
            assert_eq!(uv, [[u1, v0], [u0, v0], [u0, v1], [u1, v1]]);
            // A negative height (the geo's down faces) runs the v range upward.
            let flipped = Cube { faces: vec![FaceUv { name: "down", uv: [16.0, 28.0], size: [18.0, -2.0] }], ..c };
            let [poly] = flipped.polygons([128.0, 128.0], [0.0; 3]).try_into().unwrap();
            assert_eq!((poly.vertices[0].v, poly.vertices[2].v), (28.0 / 128.0, 26.0 / 128.0));
        }

        #[test]
        fn every_baked_uv_is_a_fraction_of_the_texture() {
            let geo = geometry();
            for shape in Shape::ALL {
                for p in all_polygons(&geo.tree(shape).unwrap()) {
                    for v in p.vertices {
                        assert!((0.0..=1.0).contains(&v.u) && (0.0..=1.0).contains(&v.v), "{shape:?}: {} {}", v.u, v.v);
                    }
                }
            }
        }

        #[test]
        fn a_cube_turns_about_its_pivot_as_geckolib_turns_it() {
            // Worked by hand through GeckoLib's frame (x negated, angles about x and y negated), then back to a y-down frame.
            let turned = |rotation| {
                let c = cube([0.0, 24.0, 0.0], [2.0; 3], [0.0, 24.0, 0.0], rotation);
                bounds(&c.polygons([16.0, 16.0], [0.0; 3]))
            };
            let (lo, hi) = turned([0.0, 0.0, 90.0]);
            near(lo, [0.0, 0.0, 0.0]);
            near(hi, [2.0, 2.0, 2.0]);
            let (lo, hi) = turned([90.0, 0.0, 0.0]);
            near(lo, [0.0, -2.0, -2.0]);
            near(hi, [2.0, 0.0, 0.0]);
            let (lo, hi) = turned([0.0, 90.0, 0.0]);
            near(lo, [0.0, -2.0, -2.0]);
            near(hi, [2.0, 0.0, 0.0]);
            let (lo, hi) = turned([0.0; 3]);
            near(lo, [0.0, -2.0, 0.0]);
            near(hi, [2.0, 0.0, 2.0]);
        }

        #[test]
        fn normals_are_unit_and_point_out_of_the_cube() {
            let geo = geometry();
            let mut checked = 0;
            for bone in &geo.bones {
                for c in bone.cubes.iter().filter(|c| c.size.iter().all(|s| *s > 0.0)) {
                    let corners = c.corners();
                    let center: [f32; 3] = std::array::from_fn(|i| corners.iter().map(|p| p[i]).sum::<f32>() / 8.0);
                    for p in c.polygons(geo.texture, [0.0; 3]) {
                        let len: f32 = p.normal.iter().map(|n| n * n).sum();
                        assert!((len - 1.0).abs() < 1e-3, "{}: {:?}", bone.name, p.normal);
                        let face: [f32; 3] = std::array::from_fn(|i| p.vertices.iter().map(|v| v.pos[i]).sum::<f32>() / 4.0);
                        let outward: f32 = (0..3).map(|i| (face[i] - center[i]) * p.normal[i]).sum();
                        assert!(outward > 0.0, "{} faces inward", bone.name);
                        checked += 1;
                    }
                }
            }
            assert!(checked > 300);
        }

        #[test]
        fn unturned_faces_look_the_way_their_geo_name_says_in_the_part_frame() {
            // GeckoLib's west face is the cube's greatest bedrock x, its up face the greatest y: a y-down frame flips the latter.
            let looking = [("west", [1.0, 0.0, 0.0]), ("east", [-1.0, 0.0, 0.0]), ("north", [0.0, 0.0, -1.0]), ("south", [0.0, 0.0, 1.0]), ("up", [0.0, -1.0, 0.0]), ("down", [0.0, 1.0, 0.0])];
            let geo = geometry();
            let mut flat = 0;
            for c in geo.bones.iter().flat_map(|b| &b.cubes).filter(|c| c.rotation == [0.0; 3]) {
                flat += usize::from(c.size.contains(&0.0));
                for (face, p) in c.faces.iter().filter(|f| !c.is_flat(f.name)).zip(c.polygons(geo.texture, [0.0; 3])) {
                    near(p.normal, looking.iter().find(|(n, _)| *n == face.name).unwrap().1);
                }
            }
            assert!(flat > 0);
        }

        #[test]
        fn the_helmet_encloses_vanillas_head_cube_and_never_the_hud() {
            let tree = geometry().tree(Shape::Helmet).unwrap();
            let head = tree.get_child("head").unwrap();
            let (lo, hi) = bounds(&all_polygons(head));
            assert!(lo[0] <= -4.0 && lo[1] <= -8.0 && lo[2] <= -4.0, "{lo:?}");
            assert!(hi[0] >= 4.0 && hi[1] >= 0.0 && hi[2] >= 4.0, "{hi:?}");
            assert!(head.get_child(HUD_BONE).is_none());
            assert_eq!(all_polygons(&tree).len(), faces_in("armorHead"));
        }

        #[test]
        fn each_piece_builds_the_humanoid_parts_it_covers() {
            let geo = geometry();
            let names = |shape| geo.tree(shape).unwrap().children().map(|(n, _)| n.to_owned()).collect::<Vec<_>>();
            assert_eq!(names(Shape::Helmet), ["head"]);
            assert_eq!(names(Shape::Chestplate), ["body", "right_arm", "left_arm"]);
            assert_eq!(names(Shape::ChestplateBlades), names(Shape::Chestplate));
            assert_eq!(names(Shape::Leggings), ["left_leg", "right_leg"]);
            assert_eq!(names(Shape::Boots), ["left_leg", "right_leg"]);
            for shape in Shape::ALL {
                let tree = geo.tree(shape).unwrap();
                for (name, part) in tree.children() {
                    assert!(!part.is_empty(), "{shape:?} {name}");
                    assert!(part.polygons.iter().all(|p| p.vertices.iter().all(|v| v.pos.iter().all(|c| c.is_finite()))));
                }
            }
        }

        #[test]
        fn the_chest_keeps_its_scarf_chain_and_the_blades_only_hang_on_the_blades_model() {
            let geo = geometry();
            let plain = geo.tree(Shape::Chestplate).unwrap();
            let armed = geo.tree(Shape::ChestplateBlades).unwrap();
            let scarf = |t: &ModelPart| {
                let mut chain = vec!["scarf"];
                let mut at = t.get_child("body").unwrap().get_child("scarf").unwrap();
                for next in ["mid1", "mid2", "bottom"] {
                    at = at.get_child(next).unwrap();
                    chain.push(next);
                }
                (chain, at.is_empty())
            };
            assert_eq!(scarf(&plain), (vec!["scarf", "mid1", "mid2", "bottom"], false));
            assert_eq!(scarf(&armed).0, scarf(&plain).0);
            for (arm, blade) in [("right_arm", "blade_right"), ("left_arm", "blade_left")] {
                assert!(plain.get_child(arm).unwrap().get_child(blade).is_none());
                assert!(!armed.get_child(arm).unwrap().get_child(blade).unwrap().is_empty());
            }
            let blades: usize = BLADE_BONES.into_iter().map(|b| geo.bone(b).unwrap().cubes.iter().map(|c| c.faces.len()).sum::<usize>()).sum();
            assert!(blades > 0);
            assert_eq!(all_polygons(&armed).len(), all_polygons(&plain).len() + blades);
            let own = faces_in("armorBody") + faces_in("armorRightArm") + faces_in("armorLeftArm");
            assert_eq!(all_polygons(&plain).len(), own);
        }

        #[test]
        fn legs_and_boots_cover_each_leg_once() {
            let geo = geometry();
            let legs = geo.tree(Shape::Leggings).unwrap();
            assert_eq!(all_polygons(&legs).len(), faces_in("armorLeftLeg") + faces_in("armorRightLeg"));
            assert!(legs.get_child("left_leg").unwrap().get_child("overlayLeftLeg").is_some());
            let boots = geo.tree(Shape::Boots).unwrap();
            assert_eq!(all_polygons(&boots).len(), faces_in("armorLeftBoot") + faces_in("armorRightBoot"));
            // Left parts sit on +x as vanilla's left_leg does.
            let (lo, _) = bounds(&all_polygons(boots.get_child("left_leg").unwrap()));
            assert!(lo[0] > -2.0);
            let (_, hi) = bounds(&all_polygons(boots.get_child("right_leg").unwrap()));
            assert!(hi[0] < 2.0);
        }

        fn chest_with(strength: bool) -> ItemStack {
            let mut stack = ItemStack::of(mod_api::__private::parts_installation::item_key(2));
            let card = CARDS.iter().position(|c| c.key == "STRENGTH").unwrap();
            let other = CARDS.iter().position(|c| c.key == "REGENERATION").unwrap();
            set_installed(&mut stack, other, Some(Installed::fresh(other)));
            if strength {
                set_installed(&mut stack, card, Some(Installed::fresh(card)));
            }
            stack
        }

        #[test]
        fn the_blades_follow_the_strength_card_on_the_chest_only() {
            let (plain, blades) = (ArmorModelRef::__new(1, 1), ArmorModelRef::__new(1, 2));
            let chest = Provider { plain, blades: Some(blades) };
            assert_eq!(chest.pick(&chest_with(false)), plain);
            assert_eq!(chest.pick(&chest_with(true)), blades);
            let helmet = Provider { plain, blades: None };
            assert_eq!(helmet.pick(&chest_with(true)), plain);
        }

        #[derive(Default)]
        struct Recorder {
            models: Vec<String>,
            trees: Vec<ModelPart>,
            attached: Vec<ItemKey>,
            refuse_model: Option<&'static str>,
        }

        impl ClientItemExtensionsRegistrar for Recorder {
            fn register_model(&mut self, name: &str, model: &ModelPart) -> Result<ArmorModelRef, String> {
                if self.refuse_model == Some(name) {
                    return Err(format!("duplicate {name}"));
                }
                self.models.push(name.to_owned());
                self.trees.push(model.clone());
                Ok(ArmorModelRef::__new(1, self.models.len() as u32))
            }

            fn register_texture(&mut self, _name: &str) -> Result<mod_api::ArmorTextureRef, String> {
                Err("the worn model binds no texture".into())
            }

            fn client_item_extensions(&mut self, item: ItemKey, _provider: Arc<dyn ClientItemExtensions>) -> Result<(), String> {
                self.attached.push(item);
                Ok(())
            }
        }

        fn set() -> [ItemKey; 4] {
            [1, 2, 3, 4].map(mod_api::__private::parts_installation::item_key)
        }

        #[test]
        fn registration_bakes_five_trees_and_attaches_one_provider_per_piece() {
            let mut ex = Recorder::default();
            register_all(&mut ex, set()).unwrap();
            assert_eq!(ex.models, Shape::ALL.map(Shape::name));
            assert_eq!(ex.attached, set());
            assert!(ex.trees.iter().all(|t| t.children().all(|(_, part)| !part.is_empty())));
            let mut names = ex.models.clone();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), 5);
        }

        #[test]
        fn a_refused_model_attaches_nothing() {
            let mut ex = Recorder { refuse_model: Some(Shape::Leggings.name()), ..Recorder::default() };
            assert!(register_all(&mut ex, set()).unwrap_err().contains("duplicate"));
            assert!(ex.attached.is_empty());
        }
    }
}
