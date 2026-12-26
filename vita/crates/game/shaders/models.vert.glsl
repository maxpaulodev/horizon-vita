// models.vert.cg for the PC preview. Keep the two in step.
uniform mat4 viewproj;
uniform vec2 fog;
attribute vec3 aPosition;
attribute vec2 aTexcoord;
attribute vec4 aColor;
varying vec2 vTexcoord;
varying vec4 vColor;
varying float vFog;
void main() {
	gl_Position = viewproj * vec4(aPosition, 1.0);
	vTexcoord = aTexcoord;
	vColor = aColor;
	vFog = clamp((length(aPosition.xz) - fog.x) * fog.y, 0.0, 1.0);
}
