use crate::species::appearance::{ColorSlot, EyeFill, EyeShape};
use crate::species::cat::Coat;
use crate::species::shark::SharkVariant;
use crate::species::sparrow::SparrowVariant;
use crate::species::SpeciesKind;

use super::Lang;

pub(super) fn species_label(sp: SpeciesKind, lang: Lang) -> &'static str {
    match (sp, lang) {
        (SpeciesKind::Cat, Lang::ZhTw) => "貓咪",
        (SpeciesKind::Shark, Lang::ZhTw) => "鯊魚",
        (SpeciesKind::RedPanda, Lang::ZhTw) => "小熊貓",
        (SpeciesKind::Sparrow, Lang::ZhTw) => "球雀",
        (SpeciesKind::Cat, Lang::En) => "Cat",
        (SpeciesKind::Shark, Lang::En) => "Shark",
        (SpeciesKind::RedPanda, Lang::En) => "Red Panda",
        (SpeciesKind::Sparrow, Lang::En) => "Sparrow",
        (SpeciesKind::Cat, Lang::Ja) => "ねこ",
        (SpeciesKind::Shark, Lang::Ja) => "サメ",
        (SpeciesKind::RedPanda, Lang::Ja) => "レッサー",
        (SpeciesKind::Sparrow, Lang::Ja) => "すずめ",
    }
}

pub(super) fn shark_variant_label(v: SharkVariant, lang: Lang) -> &'static str {
    match (v, lang) {
        (SharkVariant::Classic, Lang::ZhTw) => "經典藍鯊",
        (SharkVariant::Hammerhead, Lang::ZhTw) => "雙髻鯊",
        (SharkVariant::WhaleShark, Lang::ZhTw) => "鯨鯊",
        (SharkVariant::Orca, Lang::ZhTw) => "殺人鯨",
        (SharkVariant::Classic, Lang::En) => "Classic Shark",
        (SharkVariant::Hammerhead, Lang::En) => "Hammerhead",
        (SharkVariant::WhaleShark, Lang::En) => "Whale Shark",
        (SharkVariant::Orca, Lang::En) => "Orca",
        (SharkVariant::Classic, Lang::Ja) => "クラシックサメ",
        (SharkVariant::Hammerhead, Lang::Ja) => "シュモクザメ",
        (SharkVariant::WhaleShark, Lang::Ja) => "ジンベエザメ",
        (SharkVariant::Orca, Lang::Ja) => "シャチ",
    }
}

pub(super) fn sparrow_variant_label(v: SparrowVariant, lang: Lang) -> &'static str {
    match (v, lang) {
        (SparrowVariant::TreeSparrow, Lang::ZhTw) => "樹麻雀",
        (SparrowVariant::LongTailedTit, Lang::ZhTw) => "北長尾山雀",
        (SparrowVariant::BlackThroatedTit, Lang::ZhTw) => "紅頭長尾山雀",
        (SparrowVariant::AzureTit, Lang::ZhTw) => "灰藍山雀",
        (SparrowVariant::RedWhiskeredBulbul, Lang::ZhTw) => "紅耳鵯",
        (SparrowVariant::BarnSwallow, Lang::ZhTw) => "家燕",
        (SparrowVariant::GreatTit, Lang::ZhTw) => "大山雀",
        (SparrowVariant::LongTailedShrike, Lang::ZhTw) => "棕背伯勞",
        (SparrowVariant::TreeSparrow, Lang::En) => "Tree Sparrow",
        (SparrowVariant::LongTailedTit, Lang::En) => "Long-tailed Tit",
        (SparrowVariant::BlackThroatedTit, Lang::En) => "Red-headed Tit",
        (SparrowVariant::AzureTit, Lang::En) => "Azure Tit",
        (SparrowVariant::RedWhiskeredBulbul, Lang::En) => "Red-whiskered Bulbul",
        (SparrowVariant::BarnSwallow, Lang::En) => "Barn Swallow",
        (SparrowVariant::GreatTit, Lang::En) => "Great Tit",
        (SparrowVariant::LongTailedShrike, Lang::En) => "Long-tailed Shrike",
        (SparrowVariant::TreeSparrow, Lang::Ja) => "スズメ",
        (SparrowVariant::LongTailedTit, Lang::Ja) => "シマエナガ",
        (SparrowVariant::BlackThroatedTit, Lang::Ja) => "ズアカエナガ",
        (SparrowVariant::AzureTit, Lang::Ja) => "ルリガラ",
        (SparrowVariant::RedWhiskeredBulbul, Lang::Ja) => "コウラウン",
        (SparrowVariant::BarnSwallow, Lang::Ja) => "ツバメ",
        (SparrowVariant::GreatTit, Lang::Ja) => "シジュウカラ",
        (SparrowVariant::LongTailedShrike, Lang::Ja) => "タカサゴモズ",
    }
}


pub(super) fn coat_label(coat: Coat, lang: Lang) -> &'static str {
    match (coat, lang) {
        (Coat::Black, Lang::ZhTw) => "黑貓",
        (Coat::Orange, Lang::ZhTw) => "橘貓",
        (Coat::Bengal, Lang::ZhTw) => "豹貓",
        (Coat::Calico, Lang::ZhTw) => "三花貓",
        (Coat::MaineCoon, Lang::ZhTw) => "銀虎斑緬因貓",
        (Coat::MaineCoonRed, Lang::ZhTw) => "紅棕緬因貓",

        (Coat::Black, Lang::En) => "Black",
        (Coat::Orange, Lang::En) => "Orange Tabby",
        (Coat::Bengal, Lang::En) => "Bengal",
        (Coat::Calico, Lang::En) => "Calico",
        (Coat::MaineCoon, Lang::En) => "Silver Maine Coon",
        (Coat::MaineCoonRed, Lang::En) => "Autumn Maine Coon",

        (Coat::Black, Lang::Ja) => "黒ねこ",
        (Coat::Orange, Lang::Ja) => "茶トラ",
        (Coat::Bengal, Lang::Ja) => "ベンガル",
        (Coat::Calico, Lang::Ja) => "三毛ねこ",
        (Coat::MaineCoon, Lang::Ja) => "銀メインクーン",
        (Coat::MaineCoonRed, Lang::Ja) => "赤茶メインクーン",
    }
}

pub(super) fn eye_shape_label(sh: EyeShape, lang: Lang) -> &'static str {
    match (sh, lang) {
        (EyeShape::Elliptic, Lang::ZhTw) => "橢圓",
        (EyeShape::Circle, Lang::ZhTw) => "正圓",
        (EyeShape::Elliptic, Lang::En) => "Oval",
        (EyeShape::Circle, Lang::En) => "Circle",
        (EyeShape::Elliptic, Lang::Ja) => "だ円",
        (EyeShape::Circle, Lang::Ja) => "正円",
    }
}

pub(super) fn eye_fill_label(fl: EyeFill, lang: Lang) -> &'static str {
    match (fl, lang) {
        (EyeFill::Hollow, Lang::ZhTw) => "空心",
        (EyeFill::Filled, Lang::ZhTw) => "實心",
        (EyeFill::Hollow, Lang::En) => "Hollow",
        (EyeFill::Filled, Lang::En) => "Filled",
        (EyeFill::Hollow, Lang::Ja) => "中抜き",
        (EyeFill::Filled, Lang::Ja) => "塗り",
    }
}

pub(super) fn color_slot_label(slot: ColorSlot, lang: Lang) -> &'static str {
    match (slot, lang) {
        (ColorSlot::Fur, Lang::ZhTw) => "毛色",
        (ColorSlot::Stripe, Lang::ZhTw) => "斑紋",
        (ColorSlot::Bib, Lang::ZhTw) => "胸毛",
        (ColorSlot::EyeL, Lang::ZhTw) => "左眼",
        (ColorSlot::EyeR, Lang::ZhTw) => "右眼",
        (ColorSlot::Fur, Lang::En) => "Fur",
        (ColorSlot::Stripe, Lang::En) => "Mark",
        (ColorSlot::Bib, Lang::En) => "Bib",
        (ColorSlot::EyeL, Lang::En) => "L Eye",
        (ColorSlot::EyeR, Lang::En) => "R Eye",
        (ColorSlot::Fur, Lang::Ja) => "毛色",
        (ColorSlot::Stripe, Lang::Ja) => "模様",
        (ColorSlot::Bib, Lang::Ja) => "胸毛",
        (ColorSlot::EyeL, Lang::Ja) => "左目",
        (ColorSlot::EyeR, Lang::Ja) => "右目",
    }
}

