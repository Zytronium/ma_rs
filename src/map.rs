use std::collections::{HashMap, HashSet};
use bevy::prelude::*;
use serde::Deserialize;

pub const TILE_SIZE: f32 = 16. * 5.;
const MAP_FILE_DIR: &str = "maps/";

#[derive(Resource, Default)]
pub struct SolidGrid(pub HashSet<(i32, i32)>);

#[derive(Deserialize)]
struct TiledMap {
    width: usize,
    height: usize,
    layers: Vec<TiledLayer>,
    tilesets: Vec<TiledTileset>,
}

#[derive(Deserialize)]
struct TiledLayer {
    #[serde(default)]
    data: Vec<u32>,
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
    let map: TiledMap = serde_json::from_str(include_str!("../assets/maps/test_room.tmj")).expect("Failed to parse test_room.tmj");

    let mut lookup: HashMap<u32, (Handle<Image>, bool)> = HashMap::new();
    for tileset in &map.tilesets {
        for tile in &tileset.tiles {
            let solid = tile
                .properties
                .iter()
                .any(|p| p.name == "solid" && p.value.as_bool() == Some(true));
            let handle = asset_server.load(format!("{MAP_FILE_DIR}{}", tile.image));

            lookup.insert(tileset.firstgid + tile.id, (handle, solid));
        }
    }

    let mut solid_cells = HashSet::new();

    for (layer_index, layer) in map.layers.iter().enumerate() {
        // layers are ordered bottom to top, so index also counts as z index
        // floor = -10; walls = -9; players = 0
        let z = -10. + layer_index as f32;

        for (i, &gid) in layer.data.iter().enumerate() {
            if gid == 0 { continue; }
            let Some((handle, solid)) = lookup.get(&gid) else {
                warn!("Unknown gid {gid} at cell {i}");
                continue;
            };

            let col: usize = i % map.width;
            let row: usize = i / map.width;

            // Map's row 0 is at the top and goes up as you go down; Bevy's y is at center and goes up as you go up. Flip Y here
            let x = (col as f32 + 0.5) * TILE_SIZE;
            let y = ((map.height - 1 - row) as f32 + 0.5) * TILE_SIZE;

            let cell_y = map.height - 1 - row;
            if *solid {
                solid_cells.insert((col as i32, cell_y as i32));
            }

            let mut tile = commands.spawn((
                Sprite {
                    image: handle.clone(),
                    custom_size: Some(Vec2::new(TILE_SIZE, TILE_SIZE)),
                    ..default()
                },
                Transform::from_xyz(x, y, z),
                MapTile,
                ));
            if *solid {
                tile.insert(Solid);
            }
        }
    }
    commands.insert_resource(SolidGrid(solid_cells));
}
