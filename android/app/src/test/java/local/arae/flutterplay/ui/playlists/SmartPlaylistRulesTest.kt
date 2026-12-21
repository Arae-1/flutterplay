// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.playlists

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SmartPlaylistRulesTest {

    @Test
    fun roundTripsStructuredCriteriaWithAllFieldTypes() {
        val criteria = SmartPlaylistCriteria(
            match = SmartMatch.All,
            rules = listOf(
                SmartRule(SmartField.Title, SmartOperator.Contains, "night"),
                SmartRule(SmartField.Artist, SmartOperator.NotContains, "live"),
                SmartRule(SmartField.Genre, SmartOperator.IsMissing),
                SmartRule(SmartField.Comment, SmartOperator.IsPresent),
                SmartRule(SmartField.Year, SmartOperator.InTheRange, "1990", "1999"),
                SmartRule(SmartField.Rating, SmartOperator.Gt, "3"),
                SmartRule(SmartField.LastPlayed, SmartOperator.InTheLast, "30"),
                SmartRule(SmartField.DateAdded, SmartOperator.After, "2024-01-01"),
                SmartRule(SmartField.Loved, SmartOperator.Is, "true"),
                SmartRule(SmartField.HasCoverArt, SmartOperator.Is, "false"),
            ),
            sort = "random",
            order = SmartSortOrder.Desc,
            limit = 50,
            limitPercent = 25,
        )

        assertNull(SmartPlaylistRules.validate(criteria))

        val json = SmartPlaylistRules.serialize(criteria)
        assertNull(SmartPlaylistRules.validateRawJson(json))

        val parsed = SmartPlaylistRules.parse(json)
        assertTrue(parsed is ParsedSmartRules.Structured)
        assertEquals(criteria, (parsed as ParsedSmartRules.Structured).criteria)
    }

    @Test
    fun parsesAnyGroupAndPreservesCanonicalKeys() {
        val json = """{"any":[{"is":{"loved":true}},{"gt":{"year":2015}}],"sort":"playcount","order":"desc","limit":100}"""
        val parsed = SmartPlaylistRules.parse(json)
        assertTrue(parsed is ParsedSmartRules.Structured)
        val criteria = (parsed as ParsedSmartRules.Structured).criteria
        assertEquals(SmartMatch.Any, criteria.match)
        assertEquals(2, criteria.rules.size)
        assertEquals(SmartField.Loved, criteria.rules[0].field)
        assertEquals("true", criteria.rules[0].value)
        assertEquals(SmartField.Year, criteria.rules[1].field)
        assertEquals(SmartOperator.Gt, criteria.rules[1].operator)
        assertEquals("2015", criteria.rules[1].value)
        assertEquals("playcount", criteria.sort)
        assertEquals(SmartSortOrder.Desc, criteria.order)
        assertEquals(100, criteria.limit)
    }

    @Test
    fun fallsBackToRawModeForNestedGroupsAndUnknownOperators() {
        val nested = """{"all":[{"is":{"loved":true}},{"any":[{"gt":{"year":2020}},{"is":{"genre":"Jazz"}}]}]}"""
        val parsedNested = SmartPlaylistRules.parse(nested)
        assertTrue(parsedNested is ParsedSmartRules.Raw)
        assertEquals(nested, (parsedNested as ParsedSmartRules.Raw).json)
        assertNull(SmartPlaylistRules.validateRawJson(nested))

        val inPlaylist = """{"all":[{"inPlaylist":{"id":"p1"}}]}"""
        val parsedInPlaylist = SmartPlaylistRules.parse(inPlaylist)
        assertTrue(parsedInPlaylist is ParsedSmartRules.Raw)
        assertNull(SmartPlaylistRules.validateRawJson(inPlaylist))
    }

    @Test
    fun blankJsonReturnsDefaultStructuredCriteria() {
        val parsed = SmartPlaylistRules.parse("   ")
        assertTrue(parsed is ParsedSmartRules.Structured)
        val criteria = (parsed as ParsedSmartRules.Structured).criteria
        assertEquals(SmartPlaylistRules.defaultCriteria(), criteria)
        assertNull(SmartPlaylistRules.validate(criteria))
    }

    @Test
    fun validatesStructuredCriteriaErrors() {
        assertNotNull(SmartPlaylistRules.validate(SmartPlaylistCriteria(rules = emptyList())))
        assertNotNull(
            SmartPlaylistRules.validate(
                SmartPlaylistCriteria(rules = listOf(SmartRule(SmartField.Title, SmartOperator.Contains, ""))),
            ),
        )
        assertNotNull(
            SmartPlaylistRules.validate(
                SmartPlaylistCriteria(rules = listOf(SmartRule(SmartField.Year, SmartOperator.InTheRange, "2010", "2000"))),
            ),
        )
        assertNotNull(
            SmartPlaylistRules.validate(
                SmartPlaylistCriteria(rules = listOf(SmartRule(SmartField.LastPlayed, SmartOperator.InTheLast, "0"))),
            ),
        )
        assertNotNull(
            SmartPlaylistRules.validate(
                SmartPlaylistCriteria(rules = listOf(SmartRule(SmartField.Loved, SmartOperator.Gt, "1"))),
            ),
        )
        assertNotNull(
            SmartPlaylistRules.validate(
                SmartPlaylistCriteria(rules = listOf(SmartRule(SmartField.Loved, SmartOperator.Is, "true")), limit = 0),
            ),
        )
    }

    @Test
    fun validatesRawJsonErrors() {
        assertNotNull(SmartPlaylistRules.validateRawJson(""))
        assertNotNull(SmartPlaylistRules.validateRawJson("{not json"))
        assertNotNull(SmartPlaylistRules.validateRawJson("""{"all":[]}"""))
        assertNotNull(SmartPlaylistRules.validateRawJson("""{"all":[{"is":{"loved":true}}],"any":[{"is":{"loved":false}}]}"""))
        assertNotNull(SmartPlaylistRules.validateRawJson("""{"all":[{"bogus":{"title":"x"}}]}"""))
        assertNotNull(SmartPlaylistRules.validateRawJson("""{"all":[{"is":{"loved":true}}],"order":"sideways"}"""))
        assertNotNull(SmartPlaylistRules.validateRawJson("""{"all":[{"is":{"loved":true}}],"limitPercent":150}"""))
    }
}
