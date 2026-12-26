precision mediump float;
uniform sampler2D atlas;
varying vec2 vTexcoord;
varying vec4 vColor;
void main() { gl_FragColor = texture2D(atlas, vTexcoord) * vColor; }
