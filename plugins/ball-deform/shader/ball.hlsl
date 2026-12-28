// Draws the ball with a flat side where it was hit. The game uses this vertex shader for other
// models too: only a matrix with the mark of the plugin (`mark` in src/lib.rs) is treated as a ball.
//
// Compiled four times to content/: NRMUV has second texture coordinates, VIEW gives the direction
// to the camera to the pixel shader.

struct Scene {
    float4x4 projectionView;
    float4x4 projection;
    float4x4 view;
    float4x4 previousViewWorld;
    float4x4 previousProjection;
    float4 rest[10];
};
struct Object {
    float4x4 viewWorld;
    float4x4 world;
    float4 weights; // x: has bones
    float4 local[9];
};
struct Bones {
    float4x3 bone[32];
};
cbuffer cVSScene : register(b2) { Scene g_vsScene; };
cbuffer cVSObject : register(b5) { Object g_vsObject; };
cbuffer VSBones : register(b6) { Bones g_vsBone; Bones g_vsPrevBone; };

struct In {
    float4 position : POSITION0;
    float4 normal : NORMAL0;
    float4 tangent : TANGENT0;
    uint4 bones : BLENDINDICES0;
    float4 weights : BLENDWEIGHT0;
    float2 uv0 : TEXCOORD0;
    float2 uv1 : TEXCOORD1;
    float2 uv2 : TEXCOORD2;
    float2 uv3 : TEXCOORD3;
};
struct Out {
    float4 position : SV_Position;
    float4 color : COLOR0;
#ifdef NRMUV
    float4 uv : TEXCOORD0;
#else
    float2 uv : TEXCOORD0;
    float2 depths : TEXCOORD9;
#endif
#ifdef VIEW
    float3 toCamera : TEXCOORD4;
    float3 tangent : TEXCOORD5;
    float3 binormal : TEXCOORD6;
    float3 normal : TEXCOORD7;
#else
    float3 tangent : TEXCOORD5;
    float3 binormal : TEXCOORD6;
    float3 normal : TEXCOORD7;
#endif
    float4 places : TEXCOORD8;
#ifdef NRMUV
    float2 depths : TEXCOORD9;
#endif
};

static const float RADIUS = 0.108; // as in src/lib.rs
static const float MARK = 0.001;

struct Dent {
    float3 force;  // unit vector of the model; the flat side is where it points away from
    float along;   // length of the ball along it, 1 is round
    float size;    // the mark, a scale just over 1
    bool there;
};

// The plugin scales the ball by `size`, and by `along` in one direction. Rows times their transpose
// is then size^2 * (1 + (along^2 - 1) * force * force^T), whatever the camera and the turn are.
Dent read(float4x4 m) {
    float3 diagonal = float3(dot(m[0].xyz, m[0].xyz), dot(m[1].xyz, m[1].xyz), dot(m[2].xyz, m[2].xyz));
    float3 off = float3(dot(m[1].xyz, m[2].xyz), dot(m[0].xyz, m[2].xyz), dot(m[0].xyz, m[1].xyz));
    float mean = dot(diagonal, float3(1, 1, 1)) / 3;
    float3 d = diagonal - mean;
    float b = -sqrt(1.5 * (dot(d, d) + 2 * dot(off, off)));
    float size2 = mean - b / 3;
    float size = sqrt(size2);
    float mark = round((size - 1) / MARK);
    float along2 = 1 + b / size2;

    Dent dent;
    dent.there = mark >= 1 && mark <= 6 && abs(size - 1 - mark * MARK) < 0.00005
        && along2 > 0.2 && along2 < 0.9998;
    dent.size = size;
    dent.along = sqrt(max(along2, 0.2));
    // The mark names the largest component of the force (1 to 3), 4 to 6 if it is negative.
    float axis = mark > 3.5 ? mark - 3 : mark;
    float3 safe = min(b, -0.0001);
    float3 squares = d / safe + 1.0 / 3;
    float3 mixed = off / safe;
    float3 column = axis < 1.5 ? float3(squares.x, mixed.z, mixed.y)
        : axis < 2.5 ? float3(mixed.z, squares.y, mixed.x) : float3(mixed.y, mixed.x, squares.z);
    column /= sqrt(max(dot(column, column), 0.0001));
    dent.force = mark > 3.5 ? -column : column;
    return dent;
}

// Undoes what the matrix does to a direction of the model, but for the turn.
float3 straight(Dent dent, float3 v) {
    return v + dent.force * (dot(v, dent.force) * (1 / dent.along - 1));
}

float3 place(Dent dent, float3 p, out bool flat) {
    float depth = 2 * RADIUS * (1 - dent.along);
    float under = depth - RADIUS - dot(p, dent.force);
    flat = under > 0;
    // Flat side, then the ball goes to it: the plugin has moved it by half the depth already.
    float3 wanted = p + dent.force * (max(under, 0) - depth / 2);
    return straight(dent, wanted) / dent.size;
}

float4x3 blend(Bones b, In v) {
    return b.bone[v.bones.x] * v.weights.x + b.bone[v.bones.y] * v.weights.y
        + b.bone[v.bones.z] * v.weights.z + b.bone[v.bones.w] * v.weights.w;
}

Out main(In v) {
    float4 position = v.position;
    float4 before = v.position;
    float3 normal = v.normal.xyz;
    float3 tangent = v.tangent.xyz;
    if (g_vsObject.weights.x != 0) {
        float4x3 now = blend(g_vsBone, v);
        position.xyz = mul(v.position, now);
        normal = mul(normal, (float3x3)now);
        tangent = mul(tangent, (float3x3)now);
        before.xyz = mul(v.position, blend(g_vsPrevBone, v));
    }

    bool flat;
    Dent dent = read(g_vsObject.viewWorld);
    if (dent.there) {
        position.xyz = place(dent, position.xyz, flat);
        if (flat) {
            normal = -dent.force;
            tangent -= dent.force * dot(tangent, dent.force);
        }
        normal = straight(dent, normal);
        tangent = straight(dent, tangent);
    }
    // For motion blur.
    Dent earlier = read(g_vsScene.previousViewWorld);
    if (earlier.there) {
        before.xyz = place(earlier, before.xyz, flat);
    }

    float4 seen = mul(position, g_vsObject.viewWorld);
    float4 screen = mul(seen, g_vsScene.projection);
    float4 previous = mul(mul(before, g_vsScene.previousViewWorld), g_vsScene.previousProjection);
    float3 n = normalize(mul(normal, (float3x3)g_vsObject.viewWorld));
    float3 t = normalize(mul(tangent, (float3x3)g_vsObject.viewWorld));

    Out o;
    o.position = screen;
    o.color = float4(1, 1, 1, g_vsObject.weights.w);
#ifdef NRMUV
    o.uv = float4(v.uv0, v.uv1);
#else
    o.uv = v.uv0;
#endif
    o.depths = float2(screen.w, previous.w);
#ifdef VIEW
    o.toCamera = -normalize(seen.xyz);
#endif
    o.tangent = t;
    o.binormal = normalize(cross(n, t)) * v.tangent.w;
    o.normal = n;
    o.places = float4(screen.xy, previous.xy);
    return o;
}
