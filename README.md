# This repo creates rust binaries that can be used to control the various various TZ camera from PTZOptics

# Currently Supported Models
* PTZOptics PT30X-SE-WH-G3
  * This is a `G2 NDI` generation camera, so refer to `g2_ndi_control_api.txt` for more information


This program shall be structured into a Bin (ptzoptics), and  Lib crate. We want the lib crate to be linkable independently in other projects.