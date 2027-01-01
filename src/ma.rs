mod map;

// ---- Imports ----
use map::{Door, DoorState, SolidGrid, TILE_SIZE, ZoneData, MapTile, load_zone};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode, WindowResolution};
use bevy::audio::{AudioSink, AudioSinkPlayback, Volume};
use bevy::camera::ScalingMode;
use bevy::winit::WINIT_WINDOWS;
use winit::window::Icon;
#[cfg(target_os = "windows")]
use winit::platform::windows::WindowExtWindows;

// ---- Constants ----
const PIXEL_SCALE: f32 = 5.0;
const VIEW_HEIGHT_GAME_PX: f32 = 160.0;
const VIEW_HEIGHT_ROVER_GAME_PX: f32 = 200.0;
const HITBOX_HALF: Vec2 = Vec2::new(14., 12.);
const HITBOX_OFFSET: Vec2 = Vec2::new(0., -28.);
const DOOR_RADIUS: f32 = TILE_SIZE * 1.5;
const ROVER_INTERACTION_RADIUS: f32 = TILE_SIZE * 1.5;
const ROVER_SIZE: Vec2 = Vec2::new(40. * 5., 40. * 5.);
const ROVER_DECELERATION: f32 = 500.;
const ROVER_ACCELERATION: f32 = 350.;
const ROVER_TRACTION: f32 = 6.;
const ROVER_DRIFTING_TRACTION: f32 = 0.25;
const ROVER_TURN_SPEED: f32 = 1.5;
const ROVER_ENGINE_FADE_SECONDS: f32 = 0.333;
const ROVER_ENGINE_IDLE_VOLUME: f32 = 0.25;
const ROVER_ENGINE_MAX_VOLUME: f32 = 0.95;

// ---- Enums ----
#[derive(Clone, Copy, PartialEq)]
enum VehicleGear { Reverse, Slow, Normal, Boosting }

// ---- Plugins ----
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
        app.add_systems(Startup, (map::load_map, load_player_textures, load_rover_textures, game, start_music, start_rover_engine).chain());
        app.add_systems(Update, (update_doors, toggle_rover_mount, simulate_oxygen, player_input, move_player, orientate_player, rover_input, move_rover, update_rover_engine_sound, orientate_rover, detect_triggers, transition_zones).chain());
        /* Update systems order reasoning:
         * 1. we run update_doors first so players can enter a door one frame earlier than if we updated doors after moving the player. This is a personal preference and doesn't really matter much since it's only 1 frame of difference.
         * 2. toggle_rover_mount runs before player_input so mounting can stop player movement immediately
         * 3. simulate_oxygen runs after rover mount so that it can correctly determine whether to deplete or refill oxygen if the player just entered or exited the rover, and before player movement so low oxygen affects player movement this frame
         * 4. player_input comes next, before move_player since we have to record input before we can use it to move the player
         * 5. move_player is the next logical choice and should always be right after player_input
         * 6. orientate_player is the next logical choice since we just moved the player
         * 7. rover_input, move_rover, rover engine audio, and orientate_rover are next, in that order for the same reasons as above
         * 8. then, we want to detect any triggers
         * 9. finally, right after detecting triggers, we should run the transition fade if needed. This should always be right after detect_triggers, and doesn't have to be last.
         */
    }
}

// ---- Resources ----
#[derive(Resource)]
struct Transition {
    timer: Timer,
    fading_out: bool,
    target_map: String,
    target_spawn: String,
}

#[derive(Resource)]
struct PlayerTextures {
    front: Handle<Image>,
    back: Handle<Image>,
    left: Handle<Image>,
    right: Handle<Image>,
}

#[derive(Resource)]
struct RoverTextures {
    occupied_1: Handle<Image>,
    occupied_2: Handle<Image>,
    empty: Handle<Image>,
}

// ---- Components ----
#[derive(Component)]
struct Player {
    velocity: Vec2,
    oxygen: f32,
    breath: f32, // oxygen left in lungs - counts down from 20.0 while suffocating and helps determine severity of suffocation affects
    // NOTE: May add health, hunger, and maybe even thirst in future
}

#[derive(Component)]
struct Rover {
    throttle: f32,
    steering_dir: Vec2,
    gear: VehicleGear,
    velocity: Vec2,
    facing: Vec2,
    animation_phase: f32,
    occupied: bool,
    loaded: bool,
    // NOTE: May add fuel, structural integrity, and upgrades in future
}

#[derive(Component)]
struct RoverEngineAudio {
    fade: f32,
}

#[derive(Component)]
struct PlayerSpeed {
    // slow: f32,
    normal: f32,
    running: f32,
}

#[derive(Component)]
struct VehicleSpeed {
    reverse: f32,
    slow: f32,
    normal: f32,
    boosting: f32,
}

#[derive(Component)]
struct Curtain;

// ---- Pre-Game Setup ----
fn setup(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: VIEW_HEIGHT_GAME_PX * PIXEL_SCALE,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));

    commands.spawn((
        Curtain,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.),
            height: Val::Percent(100.),
            ..default()
        },
        BackgroundColor(Color::BLACK.with_alpha(0.)),
        GlobalZIndex(99), // Future UI overlay might be 100 if we want the overlay to go under that
        ));
}

// ---- Main Game Setup ----
fn game(mut commands: Commands, textures: Res<PlayerTextures>, zone: Res<ZoneData>) {
    let spawn_point = zone.gateway_spawn_points
        .get("player_spawn")
        .copied()
        .expect("`player_spawn` spawn point must be set.");
    let player_spawn_pos = spawn_point - HITBOX_OFFSET;

    commands.spawn((
        Sprite {
            image: textures.front.clone(),
            custom_size: Some(Vec2::new(7. * 5., 16. * 5.)),
            ..default()
        },
        Transform::from_xyz(player_spawn_pos.x, player_spawn_pos.y, 0.),
        Player { velocity: Vec2::ZERO, oxygen: 100.0, breath: 10.0 },
        PlayerSpeed {
            normal: 250.,
            running: 400.,
        },
    ));
}

// ---- Systems ----
fn start_music(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        AudioPlayer::new(asset_server.load("music/chopsticks.mp3")),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.333)),
        ));
}

fn start_rover_engine(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        AudioPlayer::new(asset_server.load("sound_effects/motor.mp3")),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.)),
        RoverEngineAudio { fade: 0. },
    ));
}

fn update_rover_engine_sound(
    mut audio_query: Query<(&mut AudioSink, &mut RoverEngineAudio)>,
    rover_query: Query<(&Rover, &VehicleSpeed)>,
    time: Res<Time>,
) {
    let Ok((mut sink, mut engine_audio)) = audio_query.single_mut() else { return; };
    let (active, target_volume, target_pitch) = if let Ok((rover, speed)) = rover_query.single() {
        let speed_factor = (rover.velocity.length() / speed.boosting.max(1.)).clamp(0., 1.);
        let active = rover.occupied && rover.loaded;
        let target_volume = if active {
            ROVER_ENGINE_IDLE_VOLUME
                + (ROVER_ENGINE_MAX_VOLUME - ROVER_ENGINE_IDLE_VOLUME) * speed_factor
        } else {
            0.
        };
        let target_pitch = if active { 1. + speed_factor * 1.75 } else { 1. };
        (active, target_volume, target_pitch)
    } else {
        (false, 0., 1.)
    };

    let target_fade = if active { 1. } else { 0. };
    let max_fade_change = time.delta_secs() / ROVER_ENGINE_FADE_SECONDS;
    engine_audio.fade += (target_fade - engine_audio.fade)
        .clamp(-max_fade_change, max_fade_change);
    sink.set_volume(Volume::Linear(target_volume * engine_audio.fade));
    sink.set_speed(target_pitch);
}

fn simulate_oxygen(
    mut player_query: Query<&mut Player>,
    rover_query: Query<&Rover>,
    zone: Res<ZoneData>,
    time: Res<Time>,
) {
    let mut player = player_query.single_mut().unwrap();
    let driving_rover = if let Ok(rover) = rover_query.single() {
        rover.occupied
    } else { false };
    let current_zone = &zone.name;

    if (current_zone == "surface" || current_zone == "the_mines") && !driving_rover {
        if player.oxygen >= 0.1 {
            // Deplete oxygen meter by 2% every second
            // TODO: once O2 meter gets below 0.5%, slow depletion exponentially
            let o2_depletion = time.delta_secs() * 2.;
            player.oxygen -= o2_depletion;
        } else {
            // Deplete player's final breath by 1 every second
            player.breath = (player.breath - time.delta_secs()).clamp(0.0, 10.0);
            // TODO: simulate suffocation effects (slower speed, dimmer screen, quieter music, & no running)
        }
    } else if driving_rover {
        // Refill oxygen meter by 2.5% every second
        let o2_refill = time.delta_secs() * 2.5;
        player.oxygen = (player.oxygen + o2_refill).clamp(0.0, 100.0);

        // Refill player's breath
        player.breath = 10.0;
        // TODO: undo any active suffocation effects
    } else {
        // Refill oxygen meter by 5% every second
        let o2_refill = time.delta_secs() * 5.;
        player.oxygen = (player.oxygen + o2_refill).clamp(0.0, 100.0);

        // Refill player's breath
        player.breath = 10.0;
        // TODO: undo any active suffocation effects
    }

    println!("Player O2 meter: {:.1}%", player.oxygen);
}

fn player_input(
    keys: Res<ButtonInput<KeyCode>>,
    controllers: Query<&Gamepad>,
    mut query: Query<(&mut Player, &PlayerSpeed)>,
    rover_query: Query<&Rover>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    transition: Option<Res<Transition>>,
) {
    let mut dir = Vec2::ZERO;
    let (mut player, spd) = query.single_mut().unwrap();
    let mut speed: f32 = spd.normal;
    let mut joystick_len = 0.;

    // ---- Gamepad controls ----
    if let Some(controller) = controllers.iter().next() {
        // Apply direction based on joystick direction
        let joystick = controller.left_stick();
        if joystick.length() >= 0.175 { // Deadzone
            dir += joystick;
            joystick_len = joystick.length();
        }
        dir += controller.dpad();

        // Apply running speed if left joystick button is pressed
        if controller.pressed(GamepadButton::South) {
            speed = spd.running;
        }
    }
    // Gamepad controls overrides keyboard controls. Keyboard left_shift to run can still apply while using gamepad joystick to move
    if dir.x + dir.y == 0. { // no controller-based movement detected
        // ---- Keyboard controls ----

        // Compute velocity for player (will be read in move_player() later during this frame)
        if keys.pressed(KeyCode::KeyW) { dir.y += 1. }
        if keys.pressed(KeyCode::KeyA) { dir.x -= 1. }
        if keys.pressed(KeyCode::KeyS) { dir.y -= 1. }
        if keys.pressed(KeyCode::KeyD) { dir.x += 1. }
    }

    // Apply running speed if left shift is held down
    if keys.pressed(KeyCode::ShiftLeft) { speed = spd.running }

    // Normalize direction and apply speed
    dir = dir.normalize_or_zero() * speed;
    // Multiply speed by joystick length if using controller
    if joystick_len > 0. {
        dir *= joystick_len.clamp(0.0, 1.0);
    }

    // Only apply velocity if transition is not running
    player.velocity = if transition.is_some() || rover_query.iter().any(|rover| rover.occupied) { Vec2::ZERO } else { dir };

    if keys.just_pressed(KeyCode::F11) {
        if let Ok(mut window) = windows.single_mut() {
            let current_mode = std::mem::replace(&mut window.mode, WindowMode::Windowed);
            window.mode = match current_mode {
                WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                _ => WindowMode::Windowed,
            };
        }
    }

}

fn toggle_rover_mount(
    keys: Res<ButtonInput<KeyCode>>,
    controllers: Query<&Gamepad>,
    transition: Option<Res<Transition>>,
    mut player_query: Query<(&mut Transform, &mut Visibility), With<Player>>,
    mut rover_query: Query<(&mut Rover, &Transform), (With<Rover>, Without<Player>)>,
    solids: Res<SolidGrid>,
) {
    if transition.is_some()
        || !(keys.just_pressed(KeyCode::KeyF)
            || controllers.iter().any(|controller| controller.just_pressed(GamepadButton::West)))
    {
        return;
    }

    let Ok((mut player_transform, mut player_visibility)) = player_query.single_mut() else { return; };
    let Ok((mut rover, rover_transform)) = rover_query.single_mut() else { return; };

    if rover.occupied {
        let rover_center = rover_transform.translation.truncate();
        let rover_half = ROVER_SIZE / 2.;
        let directions = [Vec2::Y, Vec2::X, Vec2::NEG_Y, Vec2::NEG_X];
        let dismount_position = directions.into_iter().find_map(|direction| {
            let distance = if direction.x != 0. {
                rover_half.x + HITBOX_HALF.x + 1.
            } else {
                rover_half.y + HITBOX_HALF.y + 1.
            };
            let candidate = rover_center + direction * distance - HITBOX_OFFSET;
            (!hits_wall(candidate, &solids) && !hits_rover(candidate, rover_transform)).then_some(candidate)
        });
        let Some(position) = dismount_position else { return; };

        rover.occupied = false;
        *player_visibility = Visibility::Visible;
        player_transform.translation.x = position.x;
        player_transform.translation.y = position.y;
    } else if rover.loaded
        && is_near_rover(player_transform.translation.truncate(), rover_transform.translation.truncate())
    {
        rover.occupied = true;
        *player_visibility = Visibility::Hidden;
    }
}

fn move_player(
    mut player_query: Query<(&Player, &mut Transform)>,
    mut camera_query: Query<(&mut Transform, &mut Projection), (With<Camera2d>, Without<Player>)>,
    rover_query: Query<(&Rover, &Transform), (With<Rover>, Without<Player>, Without<Camera2d>)>,
    solids: Res<SolidGrid>,
    time: Res<Time>,
) {
    let (player, mut player_pos) = player_query.single_mut().unwrap();
    let (mut camera, mut camera_projection) = camera_query.single_mut().unwrap();
    let rover = rover_query.single().ok();
    if let Some((rover, rover_transform)) = rover {
        if rover.occupied {
            if let Projection::Orthographic(orthographic) = &mut *camera_projection {
                orthographic.scaling_mode = ScalingMode::FixedVertical {
                    viewport_height: VIEW_HEIGHT_ROVER_GAME_PX * PIXEL_SCALE
                }
            }
            camera.translation.x = rover_transform.translation.x;
            camera.translation.y = rover_transform.translation.y;
            return;
        } else {
            if let Projection::Orthographic(orthographic) = &mut *camera_projection {
                orthographic.scaling_mode = ScalingMode::FixedVertical {
                    viewport_height: VIEW_HEIGHT_GAME_PX * PIXEL_SCALE
                }
            }
        }
    }
    let time_delta = time.delta_secs();
    let mut pos = player_pos.translation.truncate();

    // Try and see if player movement will collide
    let try_x = Vec2::new(pos.x + player.velocity.x * time_delta, pos.y);
    if !hits_wall(try_x, &solids)
        && rover.map_or(true, |(_, rover_transform)| !hits_rover(try_x, rover_transform))
    {
        pos.x = try_x.x;
    }
    let try_y = Vec2::new(pos.x, pos.y + player.velocity.y * time_delta);
    if !hits_wall(try_y, &solids)
        && rover.map_or(true, |(_, rover_transform)| !hits_rover(try_y, rover_transform))
    {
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

    let target = if player.velocity.x.abs() >= player.velocity.y.abs() {
        if player.velocity.x > 0. {
            &textures.right
        } else if player.velocity.x < 0. {
            &textures.left
        } else {
            return;
        }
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

fn rover_input(
    keys: Res<ButtonInput<KeyCode>>,
    controllers: Query<&Gamepad>,
    mut query: Query<(&mut Rover, &VehicleSpeed, &mut Transform)>,
    solids: Res<SolidGrid>,
    time: Res<Time>,
) {
    let q = query.single_mut().ok();
    if q.is_none() {
        return;
    }
    let (mut rover, speed, mut transform) = q.unwrap();
    if !rover.occupied {
        return;
    }
    let mut throttle = 0.;
    let mut steering_dir = 0.;
    let mut drifting = false;
    let mut gear = VehicleGear::Normal;

    // ---- Gamepad controls ----
    if let Some(controller) = controllers.iter().next() {
        // Apply steering based on horizontal joystick direction
        let joystick = controller.left_stick();
        if joystick.x.abs() >= 0.175 { // Deadzone
            steering_dir = joystick.x.clamp(-1., 1.);
        }

        let right_trigger = controller.get(GamepadButton::RightTrigger2).unwrap_or(0.);
        let left_trigger = controller.get(GamepadButton::LeftTrigger2).unwrap_or(0.);
        let right_trigger = if right_trigger >= 0.1 { right_trigger } else { 0. };
        let left_trigger = if left_trigger >= 0.1 { left_trigger } else { 0. };
        if right_trigger > 0. && left_trigger > 0. {
            throttle = 1.;
            drifting = true;
        } else {
            throttle = right_trigger - left_trigger;
        }
        drifting |= controller.pressed(GamepadButton::LeftTrigger)
            || controller.pressed(GamepadButton::RightTrigger);

        // Apply gear speed
        if controller.pressed(GamepadButton::South) {
            gear = VehicleGear::Boosting;
        } else if controller.pressed(GamepadButton::East) {
            gear = VehicleGear::Slow;
        } else {
            gear = VehicleGear::Normal;
        }
    }

    if throttle == 0. && steering_dir == 0. { // no controller-based movement detected
        // ---- Keyboard controls ----

        // Compute velocity for rover (will be read in move_rover() later during this frame)
        if keys.pressed(KeyCode::KeyW) { throttle += 1.; }
        if keys.pressed(KeyCode::KeyS) { throttle -= 1.; }
        if keys.pressed(KeyCode::KeyA) { steering_dir -= 1.; }
        if keys.pressed(KeyCode::KeyD) { steering_dir += 1.; }
        if keys.pressed(KeyCode::Space) { drifting = true; }
    }

    if gear == VehicleGear::Normal {
        // Apply gear speed if no gear input from gamepad
        if keys.pressed(KeyCode::ShiftLeft) {
            gear = VehicleGear::Boosting;
        } else if keys.pressed(KeyCode::ControlLeft) {
            gear = VehicleGear::Slow;
        } else {
            gear = VehicleGear::Normal;
        }
    }

    rover.gear = gear;

    let target_speed = match rover.gear {
        VehicleGear::Reverse => { speed.reverse }
        VehicleGear::Slow => { speed.slow }
        VehicleGear::Normal => { speed.normal }
        VehicleGear::Boosting => { speed.boosting }
    };
    let target_velocity = rover_target_velocity(
        rover.facing,
        rover.velocity,
        throttle,
        target_speed,
        speed.reverse
    );

    let is_decelerating = target_velocity.length_squared() < rover.velocity.length_squared()
        && target_velocity.dot(rover.velocity) >= 0.;
    let rate = if is_decelerating { ROVER_DECELERATION } else { ROVER_ACCELERATION };
    rover.velocity = approach_velocity(
        rover.velocity,
        target_velocity,
        rate * time.delta_secs(),
    );
    rover.velocity = apply_rover_traction(rover.velocity, rover.facing, if drifting { ROVER_DRIFTING_TRACTION} else { ROVER_TRACTION }, time.delta_secs());

    let turn_rate = rover_turn_rate(rover.facing, rover.velocity, throttle, steering_dir, speed.normal)
        * if drifting { 1.5 } else { 1. };
    if turn_rate != 0. {
        let angle = (-rover.facing.x).atan2(rover.facing.y) - turn_rate * time.delta_secs();
        let rotation = Quat::from_rotation_z(angle);
        let position = transform.translation.truncate();

        if can_move_rover_to(position, transform.rotation, position, rotation, &solids) {
            transform.rotation = rotation;
            rover.facing = (rotation * Vec3::Y).truncate();
        }
    }
}

fn move_rover(
    mut rover_query: Query<(&mut Rover, &mut Transform), (With<Rover>, Without<Player>, Without<Camera2d>)>,
    solids: Res<SolidGrid>,
    time: Res<Time>,
) {
    let Ok((mut rover, mut rover_transform)) = rover_query.single_mut() else {
        // NOTE: This not only skips if there are no rovers, but also if there are multiple.
        // As of the writing of this comment, this should never happen. However, if a second
        // rover is ever added, neither will be drivable because of this early return.
        return;
    };
    if !rover.loaded || !rover.occupied {
        return;
    }

    let time_delta = time.delta_secs();
    let mut pos = rover_transform.translation.truncate();
    let rotation = rover_transform.rotation;
    let mut velocity = rover.velocity;

    // Try and see if rover movement will collide
    let try_x = Vec2::new(pos.x + rover.velocity.x * time_delta, pos.y);
    if can_move_rover_to(pos, rotation, try_x, rotation, &solids) {
        pos.x = try_x.x;
    } else {
        velocity.x = 0.;
    }
    let try_y = Vec2::new(pos.x, pos.y + rover.velocity.y * time_delta);
    if can_move_rover_to(pos, rotation, try_y, rotation, &solids) {
        pos.y = try_y.y;
    } else {
        velocity.y = 0.;
    }

    // Move rover
    rover.velocity = velocity;
    rover_transform.translation.x = pos.x;
    rover_transform.translation.y = pos.y;
}

fn orientate_rover(mut query: Query<(&mut Rover, &mut Sprite)>, textures: Res<RoverTextures>, time: Res<Time>) {
    let Ok((mut rover, mut sprite)) = query.single_mut() else {return; };

    let moving = rover.velocity.length_squared() > 1.;
    if moving {
        rover.animation_phase = (rover.animation_phase + time.delta_secs() * rover.velocity.length() / 250. * 3.).fract();
    } else {
        rover.animation_phase = 0.;
    }

    let image = if !moving && !rover.occupied {
        &textures.empty
    } else if rover.animation_phase < 0.5 {
        &textures.occupied_1
    } else {
        &textures.occupied_2
    };

    sprite.image = image.clone();
}

fn load_player_textures(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(PlayerTextures {
        front: asset_server.load("astronaut_front.png"),
        back: asset_server.load("astronaut_back.png"),
        left: asset_server.load("astronaut_left.png"),
        right: asset_server.load("astronaut_right.png"),
    });
}

fn load_rover_textures(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(RoverTextures {
        occupied_1: asset_server.load("rover_driving_north_1.png"),
        occupied_2: asset_server.load("rover_driving_north_2.png"),
        empty: asset_server.load("rover_north.png"),
    });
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

fn hits_rover(pos: Vec2, rover_transform: &Transform) -> bool {
    let player_center = pos + HITBOX_OFFSET;
    let rover_center = rover_transform.translation.truncate();
    let rover_half = ROVER_SIZE / 2.0;
    let delta = (player_center - rover_center).abs();

    delta.x < HITBOX_HALF.x + rover_half.x
        && delta.y < HITBOX_HALF.y + rover_half.y
}

fn is_near_rover(player_pos: Vec2, rover_pos: Vec2) -> bool {
    let player_center = player_pos + HITBOX_OFFSET;
    let rover_half = ROVER_SIZE / 2.;
    let distance_to_hitbox = (player_center - rover_pos).abs() - (HITBOX_HALF + rover_half);

    distance_to_hitbox.max(Vec2::ZERO).length() <= ROVER_INTERACTION_RADIUS
}

fn detect_triggers(
    mut commands: Commands,
    transition: Option<Res<Transition>>,
    players: Query<&Transform, With<Player>>,
    zone: Res<ZoneData>,
) {
    // Skip if already fading
    if transition.is_some() { return; }

    let Ok(player) = players.single() else { return; /* Maybe handle local multiplayer in the future? */ };
    let player_hitbox = player.translation.truncate() + HITBOX_OFFSET;

    for trigger in &zone.gateway_triggers {
        let gap = (player_hitbox - trigger.center).abs();
        if gap.x <= trigger.half_size.x && gap.y <= trigger.half_size.y {
            // Log trigger, even (and especially) if something's invalid and nothing's going to happen
            info!("Triggered gateway to {}", trigger.target_map);
            
            // Skip maps that don't exist
            let path = format!("assets/maps/{}.tmj", trigger.target_map);
            if !std::path::Path::new(&path).exists() { continue; }

            commands.insert_resource(Transition {
                timer: Timer::from_seconds(0.125, TimerMode::Once),
                fading_out: true,
                target_map: trigger.target_map.clone(),
                target_spawn: trigger.target_spawn.clone(),
            });
            break;
        }
    }
}

fn transition_zones(
    mut commands: Commands,
    time: Res<Time>,
    asset_server: Res<AssetServer>,
    transition: Option<ResMut<Transition>>,
    mut curtains: Query<&mut BackgroundColor, With<Curtain>>,
    mut players: Query<&mut Transform, With<Player>>,
    mut rover_query: Query<(&mut Transform, &mut Visibility, &mut Rover), (With<Rover>, Without<Player>)>,
    rover_textures: Res<RoverTextures>,
    old_tiles: Query<Entity, With<MapTile>>,
) {
    let Some(mut transition) = transition else { return; };
    let Ok(mut curtain) = curtains.single_mut() else { return; };
    let Ok(mut player) = players.single_mut() else { return; };

    transition.timer.tick(time.delta());
    let progress = transition.timer.fraction(); // 0.0 to 1.0
    let alpha = if transition.fading_out { progress } else { 1.0 - progress };
    curtain.0.set_alpha(alpha);

    if !transition.timer.is_finished() { return; } // still fading

    if !transition.fading_out {
        commands.remove_resource::<Transition>();
        return;
    }

    // Load new zone.
    let Some(next) = load_zone(&mut commands, &transition.target_map, &asset_server) else { return; };

    // Unload old zone
    for tile in &old_tiles {
        commands.entity(tile).despawn();
    }

    // Unload rover if exists (without despawning)
    if let Ok((_, mut visibility, mut rover)) = rover_query.single_mut() {
        if rover.loaded {
            *visibility = Visibility::Hidden;
            rover.loaded = false;
        }
    }

    // Load or spawn rover
    if let Some(&rover_spawn) = next.gateway_spawn_points.get("rover_spawn") {
        // if rover already exists, load it
        if let Ok((_, mut visibility, mut rover)) = rover_query.single_mut() {
            *visibility = Visibility::Visible;
            rover.loaded = true;
        } else {
            // spawn rover
            commands.spawn((
                Sprite {
                    image: rover_textures.empty.clone(),
                    custom_size: Some(Vec2::new(ROVER_SIZE.x, ROVER_SIZE.y)),
                    ..default()
                },
                Transform::from_xyz(rover_spawn.x, rover_spawn.y, -0.5)
                    .with_rotation(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2)),
                Rover {
                    throttle: 0.0,
                    steering_dir: Vec2::from_angle(0.),
                    gear: VehicleGear::Normal,
                    velocity: Vec2::ZERO,
                    facing: Vec2::from_angle(0.),
                    animation_phase: 0.0,
                    occupied: false,
                    loaded: true
                },
                VehicleSpeed {
                    reverse: 250.,
                    slow: 200.,
                    normal: 500.,
                    boosting: 800.,
                },
            ));
        }
    }


    // Find spawn point in new zone's list
    if let Some(&entrance_point) = next.gateway_spawn_points.get(&transition.target_spawn) {
        let entrance_pos = entrance_point - HITBOX_OFFSET;
        player.translation.x = entrance_pos.x;
        player.translation.y = entrance_pos.y;
    } else {
        warn!("No gateway spawn point called {}", transition.target_spawn);
    }

    // Replace old zone data
    commands.insert_resource(next);

    transition.fading_out = false; // Now fade back in
    transition.timer.reset();
}

fn set_window_icon(_non_send: bevy::ecs::system::NonSendMarker) {
    let image = image::load_from_memory_with_format(
        include_bytes!("../assets/icon.png"),
        image::ImageFormat::Png,
    )
        .expect("Failed to load icon.png")
        .into_rgba8();

    let (width, height) = image.dimensions();
    let icon = Icon::from_rgba(image.into_raw(), width, height)
        .expect("Failed to create window icon from icon.png");

    WINIT_WINDOWS.with(|winit_windows| {
        let windows = winit_windows.borrow();
        for window in windows.windows.values() {
            window.set_window_icon(Some(icon.clone()));
            #[cfg(target_os = "windows")]
            window.set_taskbar_icon(Some(icon.clone()));
        }
    });
}

// ---- Helpers ----
fn rover_target_velocity(
    facing: Vec2,
    current_velocity: Vec2,
    throttle: f32,
    forward_speed: f32,
    reverse_speed: f32,
) -> Vec2 {
    if throttle > 0. {
        facing * forward_speed * throttle
    } else if throttle < 0. {
        if current_velocity.dot(facing) > 0. {
            Vec2::ZERO
        } else {
            -facing * reverse_speed * -throttle
        }
    } else {
        Vec2::ZERO
    }
}

fn approach_velocity(current: Vec2, target: Vec2, max_delta: f32) -> Vec2 {
    let delta = target - current;
    let distance = delta.length();

    if distance <= max_delta || distance == 0. {
        target
    } else {
        current + delta / distance * max_delta
    }
}

fn apply_rover_traction(velocity: Vec2, facing: Vec2, traction: f32, delta_secs: f32) -> Vec2 {
    let lateral_velocity = velocity - facing * velocity.dot(facing);
    velocity - lateral_velocity * (1. - (-traction * delta_secs).exp())
}

fn rover_turn_rate(facing: Vec2, velocity: Vec2, throttle: f32, steering: f32, reference_speed: f32) -> f32 {
    let signed_speed = velocity.dot(facing);
    let turn_direction = if throttle == 0. { signed_speed.signum() } else { throttle.signum() };
    if velocity.length() <= 0.01 || steering == 0. || turn_direction == 0. {
        return 0.;
    }

    let speed_factor = (velocity.length() / reference_speed).clamp(0., 1.);
    steering * ROVER_TURN_SPEED * speed_factor * turn_direction
}

fn can_move_rover_to(
    current: Vec2,
    current_rotation: Quat,
    candidate: Vec2,
    candidate_rotation: Quat,
    solids: &SolidGrid,
) -> bool {
    let half_size = ROVER_SIZE / 2.;
    let current_axes = rotation_axes(current_rotation);
    let candidate_axes = rotation_axes(candidate_rotation);
    let current_bounds = rotated_rect_aabb_half_extents(half_size, current_rotation);
    let candidate_bounds = rotated_rect_aabb_half_extents(half_size, candidate_rotation);
    let bounds = current_bounds.max(candidate_bounds);
    let min = (current.min(candidate) - bounds) / TILE_SIZE;
    let max = (current.max(candidate) + bounds - Vec2::splat(0.001)) / TILE_SIZE;
    let (x0, x1) = (min.x.floor() as i32, max.x.floor() as i32);
    let (y0, y1) = (min.y.floor() as i32, max.y.floor() as i32);

    for cx in x0..=x1 {
        for cy in y0..=y1 {
            if !solids.0.contains(&(cx, cy)) { continue; }
            let solid_center = Vec2::new(
                (cx as f32 + 0.5) * TILE_SIZE,
                (cy as f32 + 0.5) * TILE_SIZE,
            );
            let current_depth = rectangle_penetration(
                current, half_size, current_axes, solid_center, Vec2::splat(TILE_SIZE / 2.), [Vec2::X, Vec2::Y],
            );
            let candidate_depth = rectangle_penetration(
                candidate, half_size, candidate_axes, solid_center, Vec2::splat(TILE_SIZE / 2.), [Vec2::X, Vec2::Y],
            );

            if candidate_depth.is_some_and(|new_depth| {
                current_depth.is_none_or(|old_depth| new_depth > old_depth + 0.001)
            }) {
                return false;
            }
        }
    }
    true
}

fn rectangle_penetration(
    center_a: Vec2, half_a: Vec2, axes_a: [Vec2; 2],
    center_b: Vec2, half_b: Vec2, axes_b: [Vec2; 2],
) -> Option<f32> {
    let delta = center_b - center_a;
    let mut smallest_overlap = f32::INFINITY;
    for axis in axes_a.into_iter().chain(axes_b) {
        let radius_a = half_a.x * axis.dot(axes_a[0]).abs()
            + half_a.y * axis.dot(axes_a[1]).abs();
        let radius_b = half_b.x * axis.dot(axes_b[0]).abs()
            + half_b.y * axis.dot(axes_b[1]).abs();
        let overlap = radius_a + radius_b - delta.dot(axis).abs();
        if overlap <= 0. { return None; }
        smallest_overlap = smallest_overlap.min(overlap);
    }
    Some(smallest_overlap)
}

fn rotation_axes(rotation: Quat) -> [Vec2; 2] {
    [
        (rotation * Vec3::X).truncate(),
        (rotation * Vec3::Y).truncate(),
    ]
}

fn rotated_rect_aabb_half_extents(half: Vec2, rotation: Quat) -> Vec2 {
    let axes = rotation_axes(rotation);
    Vec2::new(
        half.x * axes[0].x.abs() + half.y * axes[1].x.abs(),
        half.x * axes[0].y.abs() + half.y * axes[1].y.abs(),
    )
}

// ---- Main Entry Point ----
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
        .add_systems(Startup, set_window_icon)
        .run();
}
