//! User-only horizontal-first media flow. One flat keyed list avoids reparenting
//! surviving image owners when a preceding occurrence/prose section disappears.
use super::*;

pub(super) fn sections(
    row: ReadSignal<TranscriptRow>,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
    copy: ViewCopy,
) -> AnyElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_start()
        .w_full()
        .min_w(px(0.0))
        .gap(px(0.0))
        .style_when(
            move || row.with(|row| row.sections.iter().any(|s| s.image.is_some())),
            |s| s.gap(px(space::SM)),
        )
        .child(each(
            move || row.with(|row| row.sections.clone()),
            |section| section.key,
            move |section, _| {
                // Full-width prose is a hard wrap boundary on BOTH sides. Thus
                // only maximal adjacent real image runs share grid rows. No
                // marker/label/text parsing and no cross-message grouping.
                view()
                    .min_w(px(0.0))
                    .w_full()
                    .style_when(
                        move || section.with(|s| s.image.is_some()),
                        |s| s.w(px(dimension::TRANSCRIPT_MEDIA_TILE)).flex_shrink(0.0),
                    )
                    .child(
                        when(
                            move || section.with(|s| s.image.is_some()),
                            move || image(section, true, copy),
                        )
                        .otherwise(move || {
                            section_body(
                                section,
                                row,
                                current,
                                style_kind,
                                copy,
                                computed(|| false),
                                computed(|| false),
                                false,
                            )
                        }),
                    )
            },
        ))
        .into_element()
}

pub(super) fn image(section: ReadSignal<Section>, compact: bool, copy: ViewCopy) -> AnyElement {
    each(
        move || {
            section.with(|section| {
                section
                    .image
                    .as_ref()
                    .map(|_| section.clone())
                    .into_iter()
                    .collect::<Vec<_>>()
            })
        },
        |section| {
            // SectionKey keeps equal duplicate occurrences distinct. Immutable
            // byte-pointer/MIME/label replacement retires only this request.
            (
                section.key,
                section.image.as_ref().map(|image| {
                    (
                        image.shared_bytes().as_ptr() as usize,
                        image.format().mime_type(),
                    )
                }),
                section.label.clone(),
            )
        },
        move |payload, _| {
            let payload = payload.get_untracked();
            let image = payload.image.as_ref().expect("image branch has payload");
            let key = format!(
                "image-{:?}-{:p}",
                payload.key,
                image.shared_bytes().as_ptr()
            );
            let request = image::ImageRequest::new(
                image.shared_bytes(),
                image.format().mime_type(),
                payload.label,
            );
            let labels = move || {
                copy.with(|i18n| {
                    let mut i18n = i18n.borrow_mut();
                    image::ImageLabels {
                        open: i18n.tr(MessageId::SessionImageOpen, &[]),
                        preview: i18n.tr(MessageId::SessionImagePreview, &[]),
                        copy: i18n.tr(MessageId::SessionImageCopy, &[]),
                        close: i18n.tr(MessageId::SessionImageClose, &[]),
                        loading: i18n.tr(MessageId::SessionImageLoading, &[]),
                        unavailable: i18n.tr(MessageId::SessionImageReadFailed, &[]),
                        zoom_in: i18n.tr(MessageId::SessionImageZoomIn, &[]),
                        zoom_out: i18n.tr(MessageId::SessionImageZoomOut, &[]),
                        fit: i18n.tr(MessageId::SessionImageFit, &[]),
                        actual_size: i18n.tr(MessageId::SessionImageActualSize, &[]),
                        controls_hint: i18n.tr(MessageId::SessionImageControlsHint, &[]),
                    }
                })
            };
            if compact {
                image::mount_compact(key, request, dimension::TRANSCRIPT_MEDIA_TILE, labels)
            } else {
                image::mount_with_labels(key, request, labels)
            }
        },
    )
    .into_element()
}
