mod map;

use bevy::prelude::*;
use bevy::window::{PresentMode, WindowResolution};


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
        app.add_systems(Startup, (load_player_textures, game).chain());
        app.add_systems(Startup, map::load_map);
        app.add_systems(Update, (player_input, move_player, orientate_player).chain());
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
        Transform::from_xyz(80. * 4., 80. * 5., 0.),
    ));
}

fn game(mut commands: Commands, textures: Res<PlayerTextures>) {
    commands.spawn((
        Sprite {
            image: textures.front.clone(),
            custom_size: Some(Vec2::new(7. * 5., 16. * 5.)),
            ..default()
        },
        Transform::from_xyz(80. * 4., 80. * 5., 0.),
        Player { velocity: Vec2::ZERO },
        Speed {
            normal: 250.,
            running: 400.,
        },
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
    time: Res<Time>,
) {
    let (player, mut player_pos) = player_query.single_mut().unwrap();
    let mut camera = camera_query.single_mut().unwrap();
    let time_delta = time.delta_secs();

    // Move player
    player_pos.translation.x += player.velocity.x * time_delta;
    player_pos.translation.y += player.velocity.y * time_delta;

    // Recenter camera over player
    camera.translation.x += player.velocity.x * time_delta;
    camera.translation.y += player.velocity.y * time_delta;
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
