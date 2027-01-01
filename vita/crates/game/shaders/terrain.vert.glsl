// terrain.vert.cg for the PC preview. Keep the two in step.
uniform mat4 viewproj;
uniform vec3 origin;
uniform vec3 fog;
uniform float sky;
uniform float bright;
uniform float least;
attribute vec3 aPosition;
attribute float aLight;
attribute vec2 aTexcoord;
attribute vec4 aColor;
varying vec2 vTexcoord;
varying vec4 vColor;
float curve(float l) { return l / (4.0 - 3.0 * l); }
void main() {
	vec3 p = aPosition * 0.03125 + origin;
	gl_Position = viewproj * vec4(p, 1.0);
	vTexcoord = aTexcoord;
	float s = floor(aLight * 0.0078125);
	float b = aLight - s * 128.0;
	float day = curve(s * 0.00833333) * sky;
	float lamp = curve(b * 0.00833333);
	vec3 light = clamp(vec3(least, least, least + 0.01) + day + lamp * vec3(1.0, 0.86, 0.66), 0.0, 1.0);
	vec3 dim = 1.0 - light;
	dim *= dim;
	light = mix(light, 1.0 - dim * dim, bright);
	vColor = vec4(aColor.rgb * light, clamp((length(vec3(p.x, p.y * fog.z, p.z)) - fog.x) * fog.y, 0.0, 1.0));
}
