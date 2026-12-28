//! Run on Windows or Wine without the game.
#[cfg(windows)]
#[path = "../src/hlsl.rs"]
mod hlsl;

fn main() {
    #[cfg(windows)]
    {
        let vs = b"struct Out { float4 p : SV_Position; float2 uv : TEXCOORD0; };
            Out main(float4 pos : POSITION) { Out o; o.p = pos; o.uv = pos.xy; return o; }";
        let ps = b"Texture2D tex : register(t8);
            SamplerState samp : register(s0);
            float4 main(float4 p : SV_Position, float2 uv : TEXCOORD0) : SV_Target {
                return tex.Sample(samp, uv);
            }";
        let (v, _) = hlsl::shader(vs, "vertex.hlsl", c"vs_5_0").unwrap();
        let (p, _) = hlsl::shader(ps, "pixel.hlsl", c"ps_5_0").unwrap();
        sea_shader::check((&v, &p), (&v, &p)).unwrap();
        let doc = include_str!("../../../docs/SCRIPTING.md");
        let (_, section) = doc.split_once("#### Writing HLSL").unwrap();
        let (_, example) = section.split_once("```hlsl").unwrap();
        let tint = example.split_once("```").unwrap().0.trim_start();
        hlsl::shader(tint.as_bytes(), "flash.hlsl", c"ps_5_0").unwrap();
        let error = hlsl::shader(
            b"\nfloat4 main() : SV_Target { return @; }",
            "bad.hlsl",
            c"ps_5_0",
        )
        .unwrap_err();
        assert!(
            error.contains("bad.hlsl(2") || error.contains("bad.hlsl:2"),
            "{error}"
        );
        let error = hlsl::shader(
            b"#include \"missing.h\"\nfloat4 main() : SV_Target { return 0; }",
            "inc.hlsl",
            c"ps_5_0",
        )
        .unwrap_err();
        assert!(error.contains("Sea does not support #include"), "{error}");
        println!("PASS");
    }
}
