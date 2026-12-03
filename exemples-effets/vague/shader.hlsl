// Vague : ondulation horizontale. p0 = amplitude (pixels), p1 = frequence.
// Intact a progression = 0 (p0 vaut 0) ; la piste opacite efface la fin.
float4 effet(float2 uv, float2 px)
{
    float2 q = px;
    q.x += tl_p0.x * sin(px.y / taille_image.y * tl_p0.y * 6.2831853 + progression * 12.0);
    return lire_transforme(q);
}
