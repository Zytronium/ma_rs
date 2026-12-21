# Stai.rs Behavior

- Every 3 pixels (at scale, so actually 15 px) the player travels in the direction of the stairs while on the tile, jump the player sprite down 2 pixels without moving player hitbox down.
- When player hits end of the stairs tile, teleport them to next zone
- Move z index of tile right below stairs (below bottom stair tile if double stairs) to above the player's Z index only while player is on stairs. This gives the illusion the player is disappearing behind the wall and going down the stairs
- After moving to next zone, animate player coming down/up stairs from entry point and then return control to player.
