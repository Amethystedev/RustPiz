// Dissolution : seuil de bruit fractal pilote par progression.
// p0 = largeur du lisere, p1..p3 = couleur du lisere (alpha premultiplie).
// progression = 0 : intacte ; progression = 1 : entierement dissoute.
float4 effet(float2 uv, float2 px)
{
    float4 c = lire(uv);
    float n = saturate(fbm(px / 64.0 + graine * 31.0) / 0.9375);
    float largeur = clamp(tl_p0.x, 0.001, 0.5);
    float course = 1.0 + largeur + 0.02;
    float seuil = saturate(progression) * course - largeur - 0.02;
    float d = n - seuil;
    float vie = smoothstep(0.0, 0.02, d);
    float bord = (1.0 - smoothstep(0.0, largeur, d)) * vie;
    float3 couleur = saturate(float3(tl_p0.y, tl_p0.z, tl_p0.w));
    float a = c.a * vie;
    float3 rgb = lerp(c.rgb * vie, couleur * a, bord);
    return float4(rgb, a);
}
