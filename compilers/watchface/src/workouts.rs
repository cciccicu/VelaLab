//! Direct workout shortcuts, in native sport_type order. Common entries
//! have the same number on every firmware with parameterized workouts.
//! The additional entries are selected by the renderer in profiles.rs.
use anyhow::{Context, Result};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Workout {
    pub id: u32,
    pub name: &'static str,
    #[serde(skip)]
    pub(crate) common: bool,
}

const fn common(id: u32, name: &'static str) -> Workout {
    Workout {
        id,
        name,
        common: true,
    }
}

const fn extra(id: u32, name: &'static str) -> Workout {
    Workout {
        id,
        name,
        common: false,
    }
}

/// Registered projects may spell a workout as a name or a decimal ID.
pub(crate) fn parse(value: &str) -> Result<u32> {
    if value.bytes().all(|b| b.is_ascii_digit()) {
        return value
            .parse::<u32>()
            .ok()
            .filter(|&id| id != 0)
            .context("运动项目编号需要正整数");
    }
    WORKOUTS
        .iter()
        .find(|w| w.name.eq_ignore_ascii_case(value))
        .map(|w| w.id)
        .with_context(|| format!("未知的运动项目 {value:?}，请用 workouts 查询名称和编号"))
}

pub(crate) fn lookup(id: u32) -> Result<&'static Workout> {
    WORKOUTS.iter().find(|w| w.id == id).with_context(|| {
        format!("未确认运动项目编号 {id}，请用 workouts 查询或用 workout 打开运动列表")
    })
}

pub const WORKOUTS: &[Workout] = &[
    common(1, "run"),
    common(2, "walk"),
    common(3, "treadmill"),
    common(4, "climbing"),
    common(5, "trail_run"),
    common(6, "cycling"),
    common(7, "indoor_cycling"),
    common(8, "free_training"),
    common(9, "pool_swim"),
    extra(10, "open_water_swim"),
    common(11, "elliptical"),
    common(12, "yoga"),
    common(13, "rowing_machine"),
    common(14, "jump_rope"),
    common(15, "hiking"),
    common(16, "hiit"),
    extra(17, "triathlon"),
    common(100, "sailboat"),
    common(101, "paddle_board"),
    common(102, "water_polo"),
    common(103, "aquatic_sport"),
    common(104, "surfing"),
    common(105, "canoeing"),
    common(106, "kayak_rafting"),
    common(107, "rowing"),
    common(108, "motorboat"),
    common(109, "finswimming"),
    common(110, "diving"),
    common(111, "artistic_swimming"),
    extra(112, "snorkeling"),
    common(113, "kite_surfing"),
    common(114, "indoor_surfing"),
    common(115, "dragon_boat"),
    common(200, "rock_climbing"),
    common(201, "skate"),
    common(202, "roller_skating"),
    common(203, "parkour"),
    common(204, "atv"),
    common(205, "paragliding"),
    common(206, "bicycle_moto"),
    common(207, "race_walking"),
    extra(208, "track_run"),
    common(300, "climbing_machine"),
    common(301, "climb_stairs"),
    common(302, "stepper"),
    common(303, "core_training"),
    common(304, "flexibility_training"),
    common(305, "pilates"),
    common(306, "gymnastics"),
    common(307, "stretch"),
    common(308, "strength_training"),
    common(309, "cross_fit"),
    common(310, "aerobics"),
    common(311, "physical_training"),
    common(312, "wall_ball"),
    common(313, "dumbbell_training"),
    common(314, "barbell_training"),
    common(315, "weightlifting"),
    common(316, "deadlift"),
    common(317, "burpees"),
    common(318, "sit_ups"),
    common(319, "functional_training"),
    common(320, "upper_limb_training"),
    common(321, "lower_limb_training"),
    common(322, "waist_training"),
    common(323, "back_training"),
    common(324, "spinning"),
    common(325, "walking_machine"),
    common(326, "step_training"),
    common(327, "single_bar"),
    common(328, "parallel_bars"),
    common(329, "group_callisthenics"),
    common(330, "strike"),
    common(331, "battle_rope"),
    common(332, "mixed_aerobic"),
    common(333, "indoor_walk"),
    common(399, "indoor_gym"),
    common(400, "square_dance"),
    common(401, "belly_dance"),
    common(402, "ballet"),
    common(403, "street_dance"),
    common(404, "zumba"),
    common(405, "national_dance"),
    common(406, "jazz"),
    common(407, "latin_dance"),
    common(408, "hip_hop_dance"),
    common(409, "pole_dance"),
    common(410, "breakdancing"),
    common(411, "social_dancing"),
    common(412, "modern_dancing"),
    common(499, "dance"),
    common(500, "boxing"),
    common(501, "wrestling"),
    common(502, "martial_arts"),
    common(503, "tai_chi"),
    common(504, "muay_thai"),
    common(505, "judo"),
    common(506, "taekwondo"),
    common(507, "karate"),
    common(508, "free_sparring"),
    common(509, "swordsmanship"),
    common(510, "fencing"),
    common(511, "jujitsu"),
    common(600, "football"),
    common(601, "basketball"),
    common(602, "volleyball"),
    common(603, "baseball"),
    common(604, "softball"),
    common(605, "rugby"),
    common(606, "hockey"),
    common(607, "table_tennis"),
    common(608, "badminton"),
    common(609, "tennis"),
    common(610, "cricket"),
    common(611, "handball"),
    common(612, "bowling"),
    common(613, "squash"),
    common(614, "billiards"),
    common(615, "shuttlecock"),
    common(616, "beach_football"),
    common(617, "beach_volleyball"),
    common(618, "sepak_takraw"),
    common(619, "golf"),
    common(620, "foosball"),
    common(621, "indoor_football"),
    common(622, "sandbags_ball"),
    common(623, "bocci"),
    common(624, "hihi_ball"),
    common(625, "gateball"),
    common(626, "dodgeball"),
    common(627, "shuffle_ball"),
    common(700, "outdoor_skating"),
    common(701, "curling"),
    common(702, "snow_sports"),
    common(703, "snowmobile"),
    common(704, "puck"),
    common(705, "snow_car"),
    common(706, "sled"),
    common(707, "indoor_skating"),
    common(708, "snowboarding"),
    common(709, "skiing"),
    common(710, "cross_country_skiing"),
    common(800, "archery"),
    common(801, "darts"),
    common(802, "horse_riding"),
    common(803, "tug_of_war"),
    common(804, "hula_hoop"),
    common(805, "fly_kite"),
    common(806, "fishing"),
    common(807, "frisbee"),
    common(808, "shuttlecock_kicking"),
    common(809, "swing"),
    common(810, "motion_sensing_game"),
    common(811, "game"),
    extra(812, "motion_handle_game"),
    extra(813, "passion_mode"),
    common(900, "chess"),
    common(901, "draughts"),
    common(902, "weiqi"),
    common(903, "bridge"),
    common(904, "board_games"),
    common(10000, "equestrian"),
    common(10001, "track_and_field"),
    common(10002, "racing_car"),
];
