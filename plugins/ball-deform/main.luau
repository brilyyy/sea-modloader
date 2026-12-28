-- The vertex shaders of the ball's materials. Models that are not a dented ball look as before.
local shaders = {
    ["content/ball.cso"] = {
        "GrModelShaders/fox3ddf_blin.vs",
        "GrModelShaders/fox3ddf_blin_nc.vs",
        "PesShaders/pes3ddf_boots_ggx.vs",
    },
    ["content/ball_nu.cso"] = {
        "GrModelShaders/fox3ddf_blin_nu.vs",
        "GrModelShaders/fox3ddf_blin_nu_nc.vs",
        "GrModelShaders/fox3ddf_ggx_nu.vs",
        "GrModelShaders/fox3ddf_ggx_nu_lr.vs",
        "GrModelShaders/fox3ddf_ggx_nu_nc.vs",
        "GrModelShaders/fox3ddf_ggx_nu_nc_lr.vs",
    },
    ["content/ball_nu_vr.cso"] = {
        "GrModelShaders/fox3ddf_blin_nu_vr.vs",
        "GrModelShaders/fox3ddf_blin_nu_nc_vr.vs",
    },
    ["content/ball_vr.cso"] = {
        "GrModelShaders/fox3ddf_blin_vr.vs",
        "GrModelShaders/fox3ddf_blin_nc_vr.vs",
    },
}

return {
    init = function(ctx)
        for file, names in shaders do
            for _, name in names do
                ctx.shader(name, file)
            end
        end
    end,
}
