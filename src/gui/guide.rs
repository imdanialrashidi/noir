use super::*;

pub(super) fn install_font(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "Vazirmatn".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/Vazirmatn-Regular.ttf"
        ))),
    );
    fonts
        .families
        .insert(FontFamily::Name("fa".into()), vec!["Vazirmatn".into()]);
    ctx.set_fonts(fonts);
}

// Each line is a short, purely RTL phrase. Keep the order of lines and shape
// before reversing glyphs, since egui 0.31 lays out glyphs left to right.
fn advice(id: &str) -> Option<[&'static str; 3]> {
    Some(match id {
        "noir-signature" => [
            "پرتره خیابانی در نور ابری",
            "سایه زغالی و رنگ ملایم",
            "اگر لباس مشکی تخت شد، شدت را کم کن",
        ],
        "american-90s" => [
            "عکس دوستانه در روشنایی روز",
            "رنگ گرم و بافت فیلم قدیمی",
            "برای پوست زرد، شدت را کم کن",
        ],
        "dark-masculine" => [
            "پرتره با لباس تیره و نور جانبی",
            "سایه سرد و خطوط واضح",
            "برای صورت کم‌نور، شدت را کم کن",
        ],
        "cinematic-window" => [
            "پرتره کنار پنجره با نور نرم",
            "پوست گرم و روشنایی لطیف",
            "در نور زرد اتاق، شدت را کم کن",
        ],
        "urban-street" => [
            "خیابان و معماری در روز ابری",
            "سفید سرد و آبی عمیق",
            "برای نمای نزدیک صورت، شدت را کم کن",
        ],
        "midnight-flash" => [
            "پرتره شب با فلاش مستقیم",
            "سوژه روشن و پس‌زمینه تیره",
            "اگر پیشانی برق زد، شدت را کم کن",
        ],
        "indie-rock" => [
            "کنسرت و کافه با نور کم",
            "قهوه‌ای محو و دانه‌های درشت",
            "اگر عکس نویز دارد، شدت را کم کن",
        ],
        "outdoor-explorer" => [
            "کوه و منظره در نور روز",
            "بافت برجسته و آسمان عمیق",
            "اگر سنگ‌ها زبر شدند، شدت را کم کن",
        ],
        "pacific-northwest" => [
            "جنگل و کوهستان در هوای مه‌آلود",
            "سبز زیتونی و سایه سرد",
            "اگر پوست خاکستری شد، شدت را کم کن",
        ],
        "golden-hour" => [
            "پرتره رو به غروب یا نور پشت سر",
            "درخشش نرم و رنگ عسلی",
            "اگر پوست نارنجی شد، شدت را کم کن",
        ],
        "dark-academia" => [
            "کتابخانه و کافه با نور جانبی",
            "سایه گردویی و سفید کرمی",
            "برای فضای خیلی تاریک، شدت را کم کن",
        ],
        "road-trip" => [
            "جاده و سفر در آفتاب ظهر",
            "خاک گرم و آسمان فیروزه‌ای",
            "اگر آبی غیرطبیعی شد، شدت را کم کن",
        ],
        "athletic-editorial" => [
            "پرتره ورزشی با نور از بالا",
            "تفکیک سایه و بافت واضح لباس",
            "اگر پوست زبر شد، شدت را کم کن",
        ],
        "clean-portrait" => [
            "سلفی در سایه یا کنار پنجره",
            "رنگ طبیعی پوست و کنتراست نرم",
            "اگر چهره تخت شد، شدت را کم کن",
        ],
        "editorial-black-white" => [
            "پرتره و معماری با سایه قوی",
            "سیاه و سفید با بافت نقره‌ای",
            "برای بازگشت کمی رنگ، شدت را کم کن",
        ],
        "neon-after-hours" => [
            "خیابان شب با نور تابلوها",
            "سایه سرمه‌ای و نور ارغوانی",
            "اگر پوست صورتی شد، شدت را کم کن",
        ],
        "minimal-luxury" => [
            "محصول روشن و فضای داخلی ساده",
            "رنگ بژ ملایم و سفید شفاف",
            "برای محصول رنگی، شدت را کم کن",
        ],
        "natural-enhance" => [
            "عکس روزمره در نور متعادل",
            "اصلاح ملایم نور و جزئیات",
            "برای عکس شارپ گوشی، شدت را کم کن",
        ],
        "midnight-luxury" => [
            "پرتره شب و فضای داخلی",
            "سایه سرد و پوست گرم",
            "برای کت تیره کمی سایه را روشن کن",
        ],
        "golden-california" => [
            "غروب و پرتره در فضای باز",
            "نور عسلی و آبی فیروزه‌ای",
            "اگر پوست نارنجی شد گرما را کم کن",
        ],
        "flash-editorial" => [
            "پرتره خیابانی با فلاش",
            "رنگ زنده و مشکی عمیق",
            "برای پیشانی براق نورهای روشن را کم کن",
        ],
        _ => return None,
    })
}

pub(super) fn show(ui: &mut Ui, p: &Preset) {
    if let Some(lines) = advice(&p.id) {
        ui.with_layout(Layout::top_down(Align::RIGHT), |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            for (i, line) in lines.iter().enumerate() {
                let rtl = arabic_reshaper::arabic_reshape(line)
                    .chars()
                    .rev()
                    .collect::<String>();
                let font = FontId::new(
                    if i == 0 { 16. } else { 14. },
                    FontFamily::Name("fa".into()),
                );
                ui.label(RichText::new(rtl).font(font).color(if i == 0 {
                    ACCENT
                } else {
                    Color32::LIGHT_GRAY
                }));
            }
        });
    } else {
        ui.label(&p.description);
        if !p.scenes.is_empty() {
            ui.small(&p.scenes);
        }
    }
}

#[cfg(test)]
#[test]
fn guides_cover_library() {
    for p in builtins().unwrap() {
        assert!(advice(&p.id).is_some(), "{}", p.id);
    }
}
