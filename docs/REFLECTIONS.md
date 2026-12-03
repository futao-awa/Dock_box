# 倒影实现核对

2026-12-03 读取 Cairo-Dock 官方仓库的 `src/gldit/cairo-dock-draw.c`：

https://github.com/Cairo-Dock/cairo-dock-core/blob/master/src/gldit/cairo-dock-draw.c

获取文件的 SHA-256：`7010DE0D0FB71EF80C30CCF0433C2C7EB7C58985D18E309F4B280792EA8367C0`。本地只读参考副本在 `artifacts/rust-review-v211/research/cairo-dock-draw.c`，不进入源码发布包。

核对内容：`cairo_dock_draw_frame` 处理底板轮廓，`cairo_dock_draw_icon_reflect_cairo` 以图标边缘为锚点、限定镜像区域、按横竖停靠翻转轴，再用渐变透明度衰减。反射的位移、长度和强度分别参与绘制。

本项目按用户要求保留独立 Rust / GDI+ 实现：缓存图标边缘像素的镜像，衰减全部预乘 BGRA 通道；布局为倒影预留透明区域，底板厚度只由图标大小及两侧留白决定。倒影不扩大底板或点击命中范围。参考核对不表示 Cairo-Dock 的所有主题均采用相同底板尺寸策略；未复制其 GPL 源代码。

验证：四个停靠方向、静态/悬停状态和不同内边距下，开启倒影前后底板宽高一致。真实窗口回归再次比较重排后的底板尺寸，像素测试检查镜像方向及 Alpha 衰减。
