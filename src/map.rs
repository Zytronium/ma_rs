use std::collections::{HashMap, HashSet};
use bevy::prelude::*;
use serde::Deserialize;

pub const TILE_SIZE: f32 = 16. * 5.;

#[derive(Resource, Default)]
pub struct SolidGrid(pub HashSet<(i32, i32)>);

#[derive(Clone)]
pub struct Trigger {
    pub center: Vec2,
    pub half_size: Vec2,
    pub target_map: String,
    pub target_spawn: String,
}

#[derive(Resource)]
pub struct ZoneData {
    pub gateway_spawn_points: HashMap<String, Vec2>,
    pub gateway_triggers: Vec<Trigger>,
    pub name: String,
}

#[derive(Clone, Copy, PartialEq)]
pub enum DoorState { Closed, Opening, Open, Closing }

#[derive(Component)]
pub struct Door {
    pub cell: (i32, i32),
    pub state: DoorState,
    pub timer: Timer,
    pub closed: Handle<Image>,
    pub opening: Handle<Image>,
    pub open: Handle<Image>,
}

struct DoorTextures {
    closed: Handle<Image>,
    opening: Handle<Image>,
    open: Handle<Image>,
}

struct TileInfo {
    image: Handle<Image>,
    solid: bool,
    door: Option<DoorTextures>,
    stairs: bool,
}

#[derive(Deserialize)]
struct TiledMap {
    width: usize,
    height: usize,
    tilewidth: usize,
    tileheight: usize,
    layers: Vec<TiledLayer>,
    tilesets: Vec<TiledTileset>,
}

#[derive(Deserialize)]
struct TiledLayer {
    #[serde(default)]
    data: Vec<u32>,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    objects: Vec<Object>,
}

#[derive(Deserialize)]
struct Object {
    name: String,
    #[serde(default)]
    properties: Vec<TiledProperty>,
    x: f32,
    y: f32,
    #[serde(default)]
    width: f32,
    #[serde(default)]
    height: f32,
}

#[derive(Deserialize)]
struct TiledTileset {
    firstgid: u32,
    #[serde(default)]
    tiles: Vec<TiledTile>,
}

#[derive(Deserialize)]
struct TiledTile {
    id: u32,
    image: String,
    #[serde(default)]
    properties: Vec<TiledProperty>,
}

#[derive(Deserialize)]
struct TiledProperty {
    name: String,
    value: serde_json::Value,
}

#[derive(Component)]
pub struct MapTile;

#[derive(Component)]
pub struct Solid;

pub fn load_map(mut commands: Commands, asset_server: Res<AssetServer>) {
    if let Some(info) = load_zone(&mut commands, "floor_1", &asset_server) {
        commands.insert_resource(info);
    }
}

pub fn load_zone(
    commands: &mut Commands,
    title: &str,
    asset_server: &AssetServer,
) -> Option<ZoneData> {
    let path = format!("assets/maps/{title}.tmj");
    let text = std::fs::read_to_string(path).ok()?;

    let map: TiledMap = serde_json::from_str(&text).expect(&format!("Failed to parse {}.tmj", title));

    let mut lookup: HashMap<u32, TileInfo> = HashMap::new();
    let load = |p: &str| -> Handle<Image> {
        asset_server.load(p.trim_start_matches("../").to_string())
    };

    for tileset in &map.tilesets {
        for tile in &tileset.tiles {
            let get_prop = |name: &str| {
                tile.properties.iter().find(|p| p.name == name).map(|p| &p.value)
            };
            let solid = get_prop("solid").and_then(|v| v.as_bool()).unwrap_or(false);
            let is_door = get_prop("door").and_then(|v| v.as_bool()).unwrap_or(false);
            let is_stairs = get_prop("stairs").and_then(|v| v.as_bool()).unwrap_or(false);
            let image = load(&tile.image);

            let door = if is_door {
                let opening = get_prop("door_opening_texture").and_then(|v| v.as_str());
                let open = get_prop("door_open_texture").and_then(|v| v.as_str());
                match (opening, open) {
                    (Some(a), Some(b)) => Some(DoorTextures {
                        closed: image.clone(),
                        opening: load(a),
                        open: load(b),
                    }),
                    _ => {
                        warn!("Door tile {} is missing a texture property", tile.id);
                        None
                    }
                }
            } else {
                None
            };

            lookup.insert(tileset.firstgid + tile.id, TileInfo { image, solid, door, stairs: is_stairs });
        }
    }

    let mut solid_cells = HashSet::new();

    // Loop over tiles
    for (layer_index, layer) in map.layers.iter().enumerate() {
        // skip non-tile layers
        if layer.kind != "tilelayer" {
            continue;
        }

        // layers are ordered bottom to top, so index also counts as z index
        // floor = -10; walls = -9; players = 0
        let z = -10. + layer_index as f32;

        for (i, &gid) in layer.data.iter().enumerate() {
            if gid == 0 { continue; }
            let Some(info) = lookup.get(&gid) else {
                warn!("Unknown gid {gid} at cell {i}");
                continue;
            };

            let col: usize = i % map.width;
            let row: usize = i / map.width;

            // Map's row 0 is at the top and goes up as you go down; Bevy's y is at center and goes up as you go up. Flip Y here
            let x = (col as f32 + 0.5) * TILE_SIZE;
            let y = ((map.height - 1 - row) as f32 + 0.5) * TILE_SIZE;

            let cell_y = map.height - 1 - row;

            if info.solid {
                solid_cells.insert((col as i32, cell_y as i32));
            }

            let mut tile = commands.spawn((
                Sprite {
                    image: info.image.clone(),
                    custom_size: Some(Vec2::new(TILE_SIZE, TILE_SIZE)),
                    ..default()
                },
                Transform::from_xyz(x, y, z),
                MapTile,
            ));
            if info.solid {
                tile.insert(Solid);
            }
            if let Some(d) = &info.door {
                tile.insert(Door {
                    cell: (col as i32, cell_y as i32),
                    state: DoorState::Closed,
                    timer: Timer::from_seconds(0.333, TimerMode::Once),
                    closed: d.closed.clone(),
                    opening: d.opening.clone(),
                    open: d.open.clone(),
                });
            }
        }
    }

    let scale = TILE_SIZE / map.tileheight as f32; // Assuming map.tilewidth is the same, which it should be
    let raw_height = (map.height * map.tileheight) as f32;

    let mut spawn_points: HashMap<String, Vec2> = HashMap::new();
    let mut triggers: Vec<Trigger> = Vec::new();

    // Loop over objects
    for layer in &map.layers {
        // skip non-object layers
        if layer.kind != "objectgroup" {
            continue;
        }
        for object in &layer.objects {
            let get_prop = |name: &str| {
                object.properties.iter().find(|p| p.name == name).and_then(|p| p.value.as_str())
            };
            let target_map = get_prop("target_map");
            let target_spawn = get_prop("target_spawn");
            match (target_map, target_spawn) {
                (Some(t_map), Some(t_spawn)) => {
                    // object is a trigger
                    let left = object.x * scale;
                    let right = (object.x + object.width) * scale;
                    let top = (raw_height - object.y) * scale;
                    let bottom = (raw_height - (object.y + object.height)) * scale;

                    triggers.push(Trigger {
                        center: Vec2::new((left + right) / 2.0, (top + bottom) / 2.0),
                        half_size: Vec2::new((right - left) / 2.0, (top - bottom) / 2.0),
                        target_map: t_map.to_string(),
                        target_spawn: t_spawn.to_string(),
                    });
                }
                (None, None) => {
                    spawn_points.insert(
                        object.name.clone(),
                        Vec2::new(object.x * scale, (raw_height - object.y) * scale),
                    );
                }
                _ => {
                    warn!("Gateway trigger {} is missing a property. This trigger may not work.", object.name);
                    continue;
                }
            }
        }
    }

    info!("found {} spawn points and {} triggers.", spawn_points.len(), triggers.len());
    commands.insert_resource(SolidGrid(solid_cells));

    Some(ZoneData { gateway_spawn_points: spawn_points, gateway_triggers: triggers, name: title.to_string() })
}
