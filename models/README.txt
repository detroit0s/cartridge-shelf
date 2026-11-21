YOUR OWN CONSOLE MODELS
=======================

Drop 3D model files (.glb) in this folder to replace Cartridge Shelf's built-in consoles.
Name each file after the system it replaces:

    nes.glb     snes.glb     md.glb (Genesis / Mega Drive)     n64.glb
    gb.glb      gbc.glb      gba.glb

Restart the app and it will use them. Models are scaled to fit and placed on the floor
automatically. A good source is sketchfab.com (search e.g. "retro console", then
Download -> glTF -> "glb"). Check each model's licence before using it.

FINE-TUNING (optional)
----------------------
If the cartridge doesn't line up with the slot, create models.json in this folder:

{
  "snes": {
    "slot":      [0, 1.35, -0.5],   // where the cartridge goes in: x (left/right), y (height), z (front/back)
    "rotationY": 180,               // turn the model around (degrees) if it faces the wrong way
    "rotationX": 0,                 // tip it upright if it's lying down (degrees)
    "scale":     1,                 // bigger/smaller than the default size
    "led":       [-3, 1.1, 1.9],    // optional: add a power light here
    "file":      "my-snes.glb"      // optional: use a different file name
  },
  "gb": {
    "loader": "handheld",           // top | front | handheld - how the cartridge goes in
    "stickOut": 0.4                 // how much of the cartridge sticks out of a handheld
  }
}

Units: the home consoles are about 7 units wide; a handheld about 3 wide.
Tip: the cartridge drops straight down onto "slot", so start with the slot's y at the
top of the console and move x / z until it lands in the opening.

POWER LIGHT AND SCREEN (custom models)
--------------------------------------
Custom models get a red power light and, for handhelds, a screen panel automatically.
The game boots on that screen when you start it, then the camera zooms in.
If the guess is off for your model, set it in models.json, for example:

  "gb": { "led": [-1.0, 4.3, 0.6], "screen": { "pos": [0, 4.1, 0.56], "w": 1.6, "h": 1.44 } }

  led     [x, y, z] position of the light, or false for none
  screen  pos [x, y, z] of the screen centre, w / h its size, or false for none
Home consoles (NES, SNES, ...) show the game on a TV that rises behind them.
