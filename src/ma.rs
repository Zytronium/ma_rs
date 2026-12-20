use bevy::prelude::*;
use bevy::window::{CursorOptions, PresentMode, PrimaryWindow, WindowResolution};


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
        app.add_systems(Startup, game);
        app.add_systems(Update, (player_input, move_player, orientate_player).chain());
    }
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
    commands.spawn(Camera2d);
}

/*fn hide_cursor(mut cursor_options: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    cursor_options.visible = false;
}*/

fn game(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        Sprite {
            image: asset_server.load("astronaut_front.png"),
            custom_size: Some(Vec2::new(7. * 5., 16. * 5.)),
            ..default()
        },
        Transform::from_xyz(0., 0., 0.),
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

fn move_player(mut query: Query<(&Player, &mut Transform)>, time: Res<Time>) {
    let (player, mut transform) = query.single_mut().unwrap();
    let time_delta = time.delta_secs();

    transform.translation.x += player.velocity.x * time_delta;
    transform.translation.y += player.velocity.y * time_delta;
}

fn orientate_player(mut query: Query<(&Player, &mut Sprite)>, asset_server: Res<AssetServer>) {
    let Ok((player, mut sprite)) = query.single_mut() else {return; };

    if player.velocity.x > 0. {
        sprite.image = asset_server.load("astronaut_right.png");
    } else if player.velocity.x < 0. {
        sprite.image = asset_server.load("astronaut_left.png");
    } else if player.velocity.y > 0. {
        sprite.image = asset_server.load("astronaut_back.png");
    } else if player.velocity.y < 0. {
        sprite.image = asset_server.load("astronaut_front.png");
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
