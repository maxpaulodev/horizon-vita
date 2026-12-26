// models.frag.cg for the PC preview. Keep the two in step.
precision mediump float;
uniform sampler2D atlas;
uniform vec3 fogColor;
varying vec2 vTexcoord;
varying vec4 vColor;
varying float vFog;
void main() {
	vec4 t = texture2D(atlas, vTexcoord) * vColor;
	if (t.a < 0.1) discard;
	gl_FragColor = vec4(mix(t.rgb, fogColor, vFog), t.a);
}
