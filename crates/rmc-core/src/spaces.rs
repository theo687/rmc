//! Spaces samt zugehörigen Räumen.

use futures_util::{StreamExt, pin_mut};
use matrix_sdk::Client;
use matrix_sdk_ui::eyeball_im::Vector;
use matrix_sdk_ui::spaces::{SpaceFilter, SpaceService};

use crate::engine::{Events, emit};
use crate::{CoreEvent, Space};

pub(crate) async fn watch(client: Client, events: Events) {
    let service = SpaceService::new(client).await;
    let (mut filters, stream) = service.subscribe_to_space_filters().await;
    pin_mut!(stream);
    loop {
        emit(&events, CoreEvent::Spaces(snapshot(&filters)));
        let Some(diffs) = stream.next().await else {
            break;
        };
        for diff in diffs {
            diff.apply(&mut filters);
        }
    }
}

fn snapshot(filters: &Vector<SpaceFilter>) -> Vec<Space> {
    filters
        .iter()
        .map(|filter| Space {
            id: filter.space_room.room_id.to_string(),
            name: filter.space_room.display_name.clone(),
            avatar_url: filter
                .space_room
                .avatar_url
                .as_ref()
                .map(ToString::to_string),
            level: filter.level,
            room_ids: filter.descendants.iter().map(ToString::to_string).collect(),
        })
        .collect()
}
