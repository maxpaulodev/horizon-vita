// terrain.frag.cg for the PC preview. Keep the two in step.
precision mediump float;
uniform sampler2D atlas;
uniform vec3 fogColor;
varying vec2 vTexcoord;
varying vec4 vColor;
void main() {
#ifdef FAR
	gl_FragColor = vec4(mix(vColor.rgb, fogColor, vColor.a), 1.0);
#else
	vec4 t = texture2D(atlas, vTexcoord);
#ifdef CUTOUT
	if (t.a < 0.5) discard;
#endif
#ifdef WATER
	gl_FragColor = vec4(mix(t.rgb * vColor.rgb, fogColor, vColor.a), t.a);
#else
	gl_FragColor = vec4(mix(t.rgb * vColor.rgb, fogColor, vColor.a), 1.0);
#endif
#endif
}
