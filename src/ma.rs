mod map;

use map::{Door, DoorState, SolidGrid, TILE_SIZE};
use bevy::prelude::*;
use bevy::window::{PresentMode, WindowResolution};
use bevy::audio::Volume;

const HITBOX_HALF: Vec2 = Vec2::new(14., 12.);
const HITBOX_OFFSET: Vec2 = Vec2::new(0., -28.);
const DOOR_RADIUS: f32 = TILE_SIZE * 1.5;

pub struct MainPlugin;

impl Plugin for MainPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::BLACK));
        app.add_systems(Startup, setup);
    }
}

pub struct StartGame;

impl Plugin for StartGame {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (map::load_map, load_player_textures, game, start_music).chain());
        app.add_systems(Update, (player_input, move_player, update_doors, orientate_player).chain());
    }
}

#[derive(Resource)]
struct PlayerTextures {
    front: Handle<Image>,
    back: Handle<Image>,
    left: Handle<Image>,
    right: Handle<Image>,
}

fn load_player_textures(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(PlayerTextures {
        front: asset_server.load("astronaut_front.png"),
        back: asset_server.load("astronaut_back.png"),
        left: asset_server.load("astronaut_left.png"),
        right: asset_server.load("astronaut_right.png"),
    });
}

#[derive(Component)]
struct Player {
    velocity: Vec2, // movement x, movement y
}


#[derive(Component)]
struct Speed {
    normal: f32,
    running: f32,
}

fn setup(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Transform::from_xyz(80. * 9., 80. * 6., 0.),
    ));
}

fn game(mut commands: Commands, textures: Res<PlayerTextures>) {
    commands.spawn((
        Sprite {
            image: textures.front.clone(),
            custom_size: Some(Vec2::new(7. * 5., 16. * 5.)),
            ..default()
        },
        Transform::from_xyz(80. * 24.5, 80. * 20.5, 0.),
        Player { velocity: Vec2::ZERO },
        Speed {
            normal: 250.,
            running: 400.,
        },
    ));
}

fn start_music(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        AudioPlayer::new(asset_server.load("music/chopsticks.mp3")),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.333)),
        ));
}

fn player_input(keys: Res<ButtonInput<KeyCode>>, mut query: Query<(&mut Player, &Speed)>) { // &Speed could be optional, but it's always used in games that need to move the player sprite, so it's always needed for this function.
    let mut dir = Vec2::ZERO;
    let (mut player, spd) = query.single_mut().unwrap();
    let mut speed: f32 = spd.normal;

    // Apply running speed if left shift is held down
    if keys.pressed(KeyCode::ShiftLeft) { speed = spd.running }

    // Apply velocity to player (will be read in move_player() later during this frame)
    if keys.pressed(KeyCode::KeyW) { dir.y += speed }
    if keys.pressed(KeyCode::KeyA) { dir.x -= speed }
    if keys.pressed(KeyCode::KeyS) { dir.y -= speed }
    if keys.pressed(KeyCode::KeyD) { dir.x += speed }

    player.velocity = dir;
}

fn move_player(
    mut player_query: Query<(&Player, &mut Transform)>,
    mut camera_query: Query<&mut Transform, (With<Camera2d>, Without<Player>)>,
    solids: Res<SolidGrid>,
    time: Res<Time>,
) {
    let (player, mut player_pos) = player_query.single_mut().unwrap();
    let mut camera = camera_query.single_mut().unwrap();
    let time_delta = time.delta_secs();
    let mut pos = player_pos.translation.truncate();

    // Try and see if player movement will collide
    let try_x = Vec2::new(pos.x + player.velocity.x * time_delta, pos.y);
    if !hits_wall(try_x, &solids) {
        pos.x = try_x.x;
    }
    let try_y = Vec2::new(pos.x, pos.y + player.velocity.y * time_delta);
    if !hits_wall(try_y, &solids) {
        pos.y = try_y.y;
    }

    // Move player
    player_pos.translation.x = pos.x;
    player_pos.translation.y = pos.y;

    // Recenter camera over player
    camera.translation.x = pos.x;
    camera.translation.y = pos.y;
}

fn orientate_player(mut query: Query<(&Player, &mut Sprite)>, textures: Res<PlayerTextures>) {
    let Ok((player, mut sprite)) = query.single_mut() else {return; };

    let target = if player.velocity.x > 0. {
        &textures.right
    } else if player.velocity.x < 0. {
        &textures.left
    } else if player.velocity.y > 0. {
        &textures.back
    } else if player.velocity.y < 0. {
        &textures.front
    } else {
        return;
    };

    if sprite.image != *target {
        sprite.image = target.clone();
    }
}

fn update_doors(
    time: Res<Time>,
    player_q: Query<&Transform, With<Player>>,
    mut doors: Query<(&mut Door, &mut Sprite, &Transform), Without<Player>>,
    mut solids: ResMut<SolidGrid>,
) {
    let Ok(player) = player_q.single() else { return; };
    let player_pos = player.translation.truncate();

    for (mut door, mut sprite, transform) in &mut doors {
        let near = player_pos.distance(transform.translation.truncate()) < DOOR_RADIUS;

        match door.state {
            DoorState::Closed if near => {
                door.state = DoorState::Opening;
                door.timer.reset();
                sprite.image = door.opening.clone();
            }
            DoorState::Opening => {
                door.timer.tick(time.delta());
                if door.timer.is_finished() {
                    door.state = DoorState::Open;
                    sprite.image = door.open.clone();
                    solids.0.remove(&door.cell);
                }
            }
            DoorState::Open if !near => {
                door.state = DoorState::Closing;
                door.timer.reset();
                sprite.image = door.opening.clone();
                solids.0.insert(door.cell);
            }
            DoorState::Closing => {
                door.timer.tick(time.delta());
                if door.timer.is_finished() {
                    door.state = DoorState::Closed;
                    sprite.image = door.closed.clone();
                }
            }
            _ => {}
        }
    }
}

fn hits_wall(pos: Vec2, solids: &SolidGrid) -> bool {
    let center = pos + HITBOX_OFFSET;
    let min = center - HITBOX_HALF;
    let max = center + HITBOX_HALF - Vec2::new(0.001, 0.001); // so touching an edge isn't a hit

    let (x0, x1) = ((min.x / TILE_SIZE).floor() as i32, (max.x / TILE_SIZE).floor() as i32);
    let (y0, y1) = ((min.y / TILE_SIZE).floor() as i32, (max.y / TILE_SIZE).floor() as i32);

    for cx in x0..=x1 {
        for cy in y0..=y1 {
            if solids.0.contains(&(cx, cy)) {
                return true;
            }
        }
    }
    false
}

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Ma.rs".into(),
                        resolution: WindowResolution::new(720, 480),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                })
                .set(ImagePlugin::default_nearest()),
        )
        .add_plugins(MainPlugin)
        .add_plugins(StartGame)
        .run();
}
