cbuffer Glass : register(b0) {
    float4 boxes[16];
    float4 meta[16];
    float4 place;
    float4 extent;
    float4 desk;
    float4 shape;
    float4 deskTone;
    float4 barTone;
    float4 lens;
};

Texture2D back : register(t0);
SamplerState smooth : register(s0);
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);
static const float2 KEY_LIGHT = float2(-0.5523, -0.8336);

float4 vs(uint id : SV_VertexID) : SV_Position {
    float2 t = float2((id << 1) & 2, id & 2);
    return float4(t * float2(2, -2) + float2(-1, 1), 0, 1);
}

float rbox(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return min(max(q.x, q.y), 0) + length(max(q, 0)) - r;
}

float smin(float a, float b, float k) {
    float h = max(k - abs(a - b), 0) / k;
    return min(a, b) - h * h * k * 0.25;
}

float field(float2 p) {
    int count = (int)shape.z;
    float best = 1e4;
    for (int i = 0; i < 16; i++) {
        if (i >= count) break;
        float g = meta[i].y;
        bool seen = false;
        for (int k = 0; k < i; k++) {
            if (meta[k].y == g) {
                seen = true;
                break;
            }
        }
        if (seen) continue;
        float d = rbox(p - boxes[i].xy, boxes[i].zw, meta[i].x);
        for (int j = i + 1; j < 16; j++) {
            if (j >= count) break;
            if (meta[j].y == g) {
                d = smin(d, rbox(p - boxes[j].xy, boxes[j].zw, meta[j].x), shape.x);
            }
        }
        best = min(best, d);
    }
    return best;
}

float3 tap(float2 p, float lod) {
    float2 t = clamp(p + place.zw, 0.5, extent.xy - 0.5);
    return back.SampleLevel(smooth, t * extent.zw, lod).rgb;
}

float3 blurred(float2 p, float blur) {
    float lod = log2(max(blur, 1));
    float r = blur * 0.5;
    return (2 * tap(p, lod) + tap(p + float2(r, r), lod) + tap(p + float2(-r, r), lod) + tap(p + float2(r, -r), lod) + tap(p + float2(-r, -r), lod)) / 6;
}

float3 vivid(float3 c, float amount) {
    return max(lerp(dot(c, LUMA).xxx, c, amount), 0);
}

float3 tone(float3 c, float amplitude, float gain, float m) {
    float3 lifted = vivid(amplitude * pow(max(c, 0), deskTone.y), deskTone.z);
    float3 bar = vivid(c, barTone.y) * gain;
    return lerp(bar, lifted, m);
}

float4 ps(float4 pos : SV_Position) : SV_Target {
    float2 p = pos.xy - place.xy;
    float s = shape.y;
    float e = 0.75 * s;
    float f = field(p);
    float2 n = normalize(float2(field(p + float2(e, 0)) - field(p - float2(e, 0)), field(p + float2(0, e)) - field(p - float2(0, e))) + 1e-6);
    float depth = max(-f, 0) / s;
    float rim = 1 - saturate(depth / 10);
    float bend = rim * rim * (0.75 + 0.25 * rim);
    float2 off = n * bend * shape.w * s;
    float2 ab = desk.zw - desk.xy;
    float m = 1 - saturate(dot(p - desk.xy, ab) / max(dot(ab, ab), 1e-4));
    float blur = lerp(lens.w, lens.z, m) * s;
    float3 c = float3(blurred(p + off * 1.12, blur).r, blurred(p + off, blur).g, blurred(p + off * 0.88, blur).b);
    float band = 1 - smoothstep(lens.x * 0.5, lens.x + lens.y * 2, depth);
    float3 body = lerp(tone(c, deskTone.x, barTone.x, m), tone(c, deskTone.w, barTone.z, m), band);

    float bevel = 1 - smoothstep(0.0, 9.5, depth);
    float top = saturate(dot(n, KEY_LIGHT));
    float bottom = saturate(dot(n, -KEY_LIGHT));
    float isLight = barTone.w;
    body += bevel * top * lerp(0.11, 0.24, isLight);
    body = max(body - bevel * bottom * lerp(0.09, 0.05, isLight), 0);
    return float4(saturate(body), 1);
}
